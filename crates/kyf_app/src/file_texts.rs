//! Les phrases sur les fichiers, et leurs boutons : le mot d'un onglet, les bandeaux, les questions, les refus, la reprise. Celles des
//! planches 1B, 1F, 1G, 3E, 3F et 3G. Aucune n'est écrite ailleurs.
//!
//! Quatre règles pour la fenêtre :
//!
//! 1. Un message ou un bandeau ne prend jamais le clavier. Une question le prend, sur `keyboard`, son seul bouton plein.
//! 2. Ce bouton-là ne perd jamais rien.
//! 3. [`Button::is_dangerous`] : en rouge, à gauche, jamais plein et jamais par défaut.
//! 4. Un bouton qui ne peut pas réussir n'est pas montré.

use crate::files::{
    Doomed, Failure, Foreign, FormatError, Leftover, Lock, NotOpened, Past, State, Trouble, Unopened,
    shown_name,
};
use crate::tabs::{Choice, Notice, Tab};
use crate::texts::count;
use kyf_model::{Counted, ModelError};
use kyf_storage::{Cause, Reason};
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
    pub(crate) fn days(self) -> i64 {
        // L'année commence en mars : le 29 février est alors son dernier jour.
        let (year, month) = (i64::from(self.year), i64::from(self.month));
        let (year, month) = if month <= 2 {
            (year - 1, month + 9)
        } else {
            (year, month - 3)
        };
        year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + i64::from(self.day)
    }

    /// « 14 h 28 ».
    pub(crate) fn time(self) -> String {
        format!("{}\u{a0}h\u{a0}{:02}", self.hour, self.minute)
    }
}

impl Clock<'_> {
    /// « 14 h 28 », « hier à 17 h 05 », « le 18 déc. à 9 h 40 ».
    pub fn when(&self, time: Duration) -> String {
        let (age, then) = self.age(time);
        match age {
            0 => then.time(),
            1 => format!("hier à {}", then.time()),
            _ => format!("le {} à {}", self.date(then), then.time()),
        }
    }

    /// Combien de jours depuis ce temps, et son heure locale.
    pub(crate) fn age(&self, time: Duration) -> (i64, Moment) {
        let then = (self.local)(time);
        (self.now.days() - then.days(), then)
    }

    /// « 14 h 28 », « hier », « 24 déc. » : pour une colonne étroite.
    pub fn day(&self, time: Duration) -> String {
        let (age, then) = self.age(time);
        match age {
            0 => then.time(),
            1 => "hier".to_owned(),
            _ => self.date(then),
        }
    }

    /// « à 14 h 28 », « hier », « le 24 déc. », « en 2025 ».
    fn short(&self, time: Duration) -> String {
        let (age, then) = self.age(time);
        match age {
            0 => format!("à {}", then.time()),
            1 => "hier".to_owned(),
            _ if then.year == self.now.year => format!("le {}", self.date(then)),
            _ => format!("en {}", then.year),
        }
    }

    /// « 1er déc. », « 24 déc. 2025 ».
    fn date(&self, then: Moment) -> String {
        let month = MONTHS.get(usize::from(then.month).wrapping_sub(1)).unwrap_or(&"");
        let day = if then.day == 1 {
            "1er".to_owned()
        } else {
            then.day.to_string()
        };
        let year = if then.year == self.now.year {
            String::new()
        } else {
            format!(" {}", then.year)
        };
        format!("{day}\u{a0}{month}{year}")
    }

    /// « à 14 h 28 », « hier à 17 h 05 ».
    pub(crate) fn at(&self, time: Duration) -> String {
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

/// Le mot de l'onglet, et sa force. `None` : pas de mot. Un schéma enregistré a sa croix ; un point dit « pas encore écrit », ou « sans
/// fichier ».
pub fn word(state: State) -> Option<(&'static str, Tone)> {
    use Tone::{Alert, Warning};
    Some(match state {
        State::Saved | State::Modified | State::Writing | State::NoFile => return None,
        State::ReadOnly(_) => ("lecture seule", Warning),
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
            Some(time) => return spaced(&format!("Enregistré {}", clock.at(time))),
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
    spaced(whole)
}

/// Les plus larges de [`short`], pour garder leur place.
pub const SHORT: [&str; 3] = [
    "Enregistré à 00 h 00",
    "Pas encore de fichier",
    "Enregistré le 30 sept.",
];

/// L'état dans l'en-tête, où sa place ne change pas : sans l'heure d'un autre jour, ni le brouillon. Le menu et la bulle ont [`line`].
pub fn short(tab: &Tab, now: Duration, clock: Clock<'_>) -> String {
    let saved = tab.keeping().place().and_then(|place| place.modified);
    match (tab.state(now), saved) {
        (State::Saved, Some(time)) => spaced(&format!("Enregistré {}", clock.short(time))),
        (State::NoFile, _) => "Pas encore de fichier".to_owned(),
        _ => line(tab, now, clock),
    }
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
    /// [`crate::tabs::Tabs::show`].
    Show,
    /// [`crate::tabs::Tabs::reopen`].
    Reopen,
    /// Choisir un fichier à ouvrir.
    Open,
    /// Fermer cette fenêtre-là. Rien d'autre ne se passe.
    Close,
    /// « Annuler » : rien n'est écrit. Échap fait pareil.
    Cancel,
    /// [`crate::tabs::Tabs::open_spare`].
    OpenSpare,
    /// [`crate::tabs::Tabs::replace`].
    Replace,
    /// [`crate::tabs::Tabs::accept_in_clear`].
    InClear,
    /// [`crate::tabs::Tabs::close_anyway`].
    Lose,
    /// [`crate::tabs::Tabs::stay`].
    Stay,
    /// Revenir au texte que le schéma a refusé.
    TextBack,
    /// Le copier, puis fermer. Vrai : il y en a plusieurs.
    CopyText(bool),
    /// Fermer sans lui. De même.
    LoseText(bool),
    /// [`crate::tabs::Tabs::choose`].
    Pick(Choice),
    /// [`crate::tabs::Tabs::take`], à la place du fichier.
    Resume,
    /// [`crate::tabs::Tabs::take`], à côté du fichier.
    Both,
    /// [`crate::tabs::Tabs::set_aside`].
    SetAside,
    /// Fait ce qui est choisi sur chaque ligne.
    Continue,
    /// « Annuler », après la Corbeille : [`crate::tabs::Tabs::restore`].
    Restore,
    /// [`crate::tabs::Tabs::erase`], à [`crate::tabs::Question::Erase`].
    Erase,
    /// Pareil, quand le fichier est déjà parti : il ne reste que ce que ce poste garde.
    EraseKept,
    /// [`crate::tabs::Tabs::erase`], à [`crate::tabs::Question::NoBin`].
    EraseFile,
    /// [`crate::tabs::Tabs::spare`].
    KeepFile,
    /// [`crate::tabs::Tabs::open_beside`].
    OpenBeside,
    /// [`crate::tabs::Tabs::go_back`].
    GoBack,
    /// [`crate::tabs::Tabs::forget_recent`].
    Forget,
    /// Effacer les versions anciennes de tous les schémas : [`crate::tabs::Tabs::thin_versions`].
    EraseVersions,
    /// Ne garder que tant de versions de chaque schéma.
    KeepFewer(usize),
}

const ELSEWHERE: Button = Button::SaveAs("Enregistrer ailleurs…");
const SAVE_AS: Button = Button::SaveAs("Enregistrer sous…");
const COPY: Button = Button::SaveAs("Enregistrer une copie…");
const SAVE: Button = Button::SaveAs("Enregistrer…");
const OTHER_NAME: Button = Button::SaveAs("Choisir un autre nom…");
const OTHER_FOLDER: Button = Button::SaveAs("Choisir un autre dossier…");

impl Button {
    /// Son texte.
    pub fn text(self) -> &'static str {
        match self {
            Self::SaveAs(text) => text,
            Self::Retry => "Réessayer",
            Self::Choose | Self::Pick(Choice::Again) => "Choisir…",
            Self::Find => "Chercher le fichier…",
            Self::Show => "Voir l'onglet",
            Self::Reopen => "Rouvrir",
            Self::Open => "Choisir un autre fichier…",
            Self::Close => "Fermer",
            Self::Cancel => "Annuler",
            Self::OpenSpare => "Ouvrir cette version",
            Self::Replace => "Remplacer",
            Self::InClear => "Enregistrer sans protection",
            Self::Lose => "Fermer sans garder",
            Self::Stay => "Rester",
            Self::TextBack => "Revenir au texte",
            Self::CopyText(false) => "Copier le texte et fermer",
            Self::CopyText(true) => "Copier les textes et fermer",
            Self::LoseText(false) => "Fermer sans ce texte",
            Self::LoseText(true) => "Fermer sans ces textes",
            Self::Pick(Choice::Beside) => "Enregistrer la mienne à côté",
            Self::Pick(Choice::Mine) => "Garder la mienne",
            Self::Pick(Choice::Theirs) => "Prendre celle du disque",
            Self::Pick(Choice::Later) => "Plus tard",
            Self::Resume => "Reprendre",
            Self::Both => "Voir les deux",
            Self::SetAside => "Écarter",
            Self::Continue => "Continuer",
            Self::Restore => "Annuler",
            Self::Erase => "Supprimer pour de bon",
            Self::EraseKept => "Effacer",
            Self::EraseFile => "Effacer le fichier",
            Self::KeepFile => "Garder le fichier",
            Self::OpenBeside => "Ouvrir à côté",
            Self::GoBack => "Revenir à cette version",
            Self::Forget => "Retirer de la liste",
            Self::EraseVersions => "Effacer",
            Self::KeepFewer(_) => "En garder moins",
        }
    }

    /// La ligne sous son texte, pour les choix d'un conflit.
    pub fn detail(self) -> Option<&'static str> {
        match self {
            Self::Pick(Choice::Beside) => Some("Les deux fichiers restent"),
            Self::Pick(Choice::Mine) => Some("Elle remplace celle du disque"),
            Self::Pick(Choice::Theirs) => Some("Elle remplace la vôtre dans cette fenêtre"),
            _ => None,
        }
    }

    /// Vrai s'il ne doit jamais être celui par défaut : il perd du travail, remplace un fichier ou lève une protection.
    pub fn is_dangerous(self) -> bool {
        matches!(
            self,
            Self::Replace
                | Self::InClear
                | Self::Lose
                | Self::LoseText(_)
                | Self::Erase
                | Self::EraseKept
                | Self::EraseFile
                | Self::EraseVersions
                | Self::KeepFewer(_)
        )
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
    /// Ses boutons, dans l'ordre. Aucun n'est plein, et aucun ne prend le clavier.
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
            &[Button::Find, SAVE_AS],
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
            let (title, before, after, buttons): (_, _, _, &[Button]) = match keeping.failure() {
                Some(failure) if is_too_large(failure) => {
                    // Ailleurs, la limite est la même.
                    let limit = "Un fichier ne peut pas dépasser 136 Mo.";
                    ("Non enregistré : ce schéma est trop gros.", limit, None, &[])
                }
                failure => match failure.and_then(Failure::cause) {
                    Some(Cause::Refused) => (
                        "Non enregistré : Windows refuse l'écriture.",
                        "Windows protège peut-être ce dossier.",
                        None,
                        &[Button::Retry, ELSEWHERE],
                    ),
                    Some(Cause::ReadOnly) => (
                        "Non enregistré : ce fichier est maintenant en lecture seule.",
                        "",
                        None,
                        &[Button::Retry, ELSEWHERE],
                    ),
                    Some(Cause::Exposed) => (
                        "Non enregistré : Windows ne protège pas ce fichier.",
                        "",
                        None,
                        &[Button::Retry, ELSEWHERE],
                    ),
                    // Réessayer donnerait la même réponse.
                    Some(Cause::RightsLost) => (
                        "Non enregistré : écrire ici changerait qui peut ouvrir ce fichier.",
                        "",
                        None,
                        &[ELSEWHERE],
                    ),
                    _ => (
                        "Non enregistré : l'écriture a échoué.",
                        "",
                        failure.map(|failure| format!("Code : {}.", failure.code())),
                        &[Button::Retry, ELSEWHERE],
                    ),
                },
            };
            let parts = [before.to_owned(), failed(), after.unwrap_or_default()];
            let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
            return Some(Banner {
                title: spaced(title),
                text: spaced(&parts.join(" ")),
                tone: Tone::Alert,
                buttons: buttons.to_vec(),
            });
        }
        State::ReadOnly(lock) => {
            let text = locked(lock).to_owned();
            (Tone::Warning, "Lecture seule.", text, &[COPY])
        }
        State::Unkept => {
            let is_full = |failure: Option<&Failure>| failure.and_then(Failure::cause) == Some(Cause::Full);
            let is_heavy = exceeds(tab);
            let text = if is_heavy {
                "Ce schéma dépasse 136 Mo. Supprimez-en une partie avant de fermer."
            } else if is_full(keeping.copy_failure()) || is_full(keeping.failure()) {
                "Le disque est plein. Libérez de la place, ou enregistrez ailleurs avant de fermer."
            } else {
                "Enregistrez ailleurs avant de fermer."
            };
            (
                Tone::Alert,
                "Votre travail n'est gardé nulle part.",
                text.to_owned(),
                if is_heavy { &[] } else { &[ELSEWHERE] },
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

fn is_too_large(failure: &Failure) -> bool {
    match failure {
        Failure::Storage(error) => error.cause == Cause::TooLarge,
        Failure::Format(error) => matches!(
            error,
            FormatError::TooLarge(_) | FormatError::Model(ModelError::TooLarge)
        ),
        Failure::Unsure | Failure::Taken(_) | Failure::Moving | Failure::Late | Failure::Crash => false,
    }
}

/// Vrai si ce schéma est trop gros pour un fichier : l'enregistrer ailleurs échouerait aussi.
fn exceeds(tab: &Tab) -> bool {
    let failures = [tab.keeping().copy_failure(), tab.keeping().failure()];
    failures.into_iter().flatten().any(is_too_large)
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

/// Essayer de modifier un schéma que l'on regarde seulement, pour cette raison. Une copie ne se modifierait pas mieux s'il vient d'une autre
/// version.
pub fn read_only(lock: Option<Lock>) -> Phrase {
    if let Some(Lock::Newer) = lock {
        return phrase(
            None,
            "Lecture seule : cette version de kyfTopo ne peut pas modifier ce schéma.",
            None,
        );
    }
    phrase(
        None,
        "Lecture seule : enregistrez une copie pour la modifier.",
        Some(COPY),
    )
}

/// À l'ouverture d'un fichier qui a des réglages d'une autre version.
const UNSHOWN: &str = "Ce fichier contient des réglages que cette version ne montre pas. Ils sont gardés. Une copie d'équipement ne les reprend pas.";
const ALREADY_OPEN: &str = " était déjà ouvert. Voici son onglet.";
const VERSIONS_STAYED: &str = "Ses versions précédentes sont restées à l'ancienne place.";

/// Un message bref.
pub fn notice(notice: &Notice) -> Phrase {
    let bold = |name: &str, text: &str, button| phrase(Some(name), text, button);
    match notice {
        Notice::Saved(name) => bold(name, " est enregistré.", None),
        Notice::Reloaded(name) => bold(name, " a changé ailleurs. Voici la nouvelle version.", None),
        Notice::AlreadyOpen(name) => bold(name, ALREADY_OPEN, None),
        Notice::Thinned(erased) => crate::settings::page::erased(*erased),
        Notice::VersionsStayed(name, was_open, _) => {
            let found = if *was_open {
                ALREADY_OPEN
            } else {
                " est retrouvé."
            };
            bold(name, &format!("{found} {VERSIONS_STAYED}"), None)
        }
        Notice::TakenBy(name) => bold(
            name,
            " est ouvert dans un autre onglet. Choisissez un autre nom.",
            None,
        ),
        Notice::LostFile {
            name,
            away,
            is_open,
            is_kept,
        } => {
            let was = if *is_open { "est déjà" } else { "était" };
            let next = if *is_kept {
                "son brouillon est gardé"
            } else {
                "enregistrez-le sous un autre nom"
            };
            let was = format!("{was} ouvert dans un autre onglet");
            match away {
                None => {
                    let text = format!(" {was}. Ce travail-ci n'a plus de fichier : {next}.");
                    bold(name, &text, Some(SAVE_AS))
                }
                Some(own) => {
                    let text = format!(" n'a plus de fichier : {next}. «\u{a0}{name}\u{a0}» {was}.");
                    bold(own, &text, Some(SAVE_AS))
                }
            }
        }
        Notice::ClosedWithoutFile(name) => {
            bold(name, " fermé. Son brouillon est gardé.", Some(Button::Reopen))
        }
        Notice::ClosedUnsaved(name, failure) => {
            let text = format!(" n'est pas enregistré. {} Son brouillon est gardé.", why(failure));
            bold(name, &text, Some(Button::Reopen))
        }
        Notice::Waiting(name) => bold(
            name,
            " a aussi un travail que vous avez fermé, et qui n'est pas dans le fichier.",
            Some(Button::Reopen),
        ),
        Notice::Unshown => phrase(None, UNSHOWN, None),
        Notice::Back(name) => bold(
            name,
            " n'avait pas de fichier. Le voici, comme vous l'aviez laissé.",
            Some(SAVE),
        ),
        Notice::Imported(name) => bold(name, " est importé.", Some(SAVE)),
        Notice::Failed(name, failure) => {
            bold(name, &format!(" n'est pas enregistré. {}", why(failure)), None)
        }
        Notice::Blocked(name) => bold(
            name,
            " n'est pas enregistré. Windows refuse l'écriture dans ce dossier. Regardez « Accès contrôlé aux dossiers » dans \
             Sécurité Windows.",
            None,
        ),
        Notice::InClear(name) => bold(
            name,
            " est enregistré, mais Windows ne protège pas cette copie. D'autres personnes pourraient la lire.",
            None,
        ),
        Notice::NotSetAside(name, failure) => {
            let text = format!(" n'a pas pu être écarté : il est toujours là. {}", why(failure));
            bold(name, &text, None)
        }
        Notice::Recycled(name, was_open) => {
            let text = if *was_open {
                " mis à la Corbeille de Windows. Son onglet est fermé."
            } else {
                " mis à la Corbeille de Windows."
            };
            bold(name, text, Some(Button::Restore))
        }
        Notice::Restored(name) => bold(name, " est revenu à sa place.", None),
        Notice::NotRestored(name, failure) if failure.cause() == Some(Cause::Missing) => bold(
            name,
            " n'est plus dans la Corbeille de Windows : il n'est pas revenu.",
            None,
        ),
        Notice::NotRestored(name, failure) => {
            let text = format!(" est toujours dans la Corbeille de Windows. {}", why(failure));
            bold(name, &text, None)
        }
        Notice::NotRemoved(name, failure) => {
            let text = format!(" n'a pas été supprimé. {}", why(failure));
            bold(name, &text, None)
        }
        Notice::NotRecycled(name, is_open) => bold(
            name,
            " n'est pas à la Corbeille. Son dernier travail n'est pas enregistré.",
            is_open.then_some(Button::Show),
        ),
        Notice::OpenElsewhere(name) => bold(
            name,
            " n'a pas été supprimé. Un onglet l'a ouvert par un autre chemin.",
            Some(Button::Show),
        ),
        Notice::Erased(name) => bold(name, " est effacé.", None),
        Notice::Cleared(name) => bold(name, " : ce poste n'en garde plus rien.", None),
        Notice::PartlyErased(name, left, will_finish) => {
            let text = format!(" est effacé, mais {}", left_here(*left, *will_finish));
            bold(name, &text, None)
        }
        Notice::PartlyCleared(name, left, will_finish) => {
            bold(name, &format!(" : {}", left_here(*left, *will_finish)), None)
        }
        Notice::EraseCut(name, _) => bold(
            name,
            " : l'effacement a été interrompu. Ce que ce poste en garde est toujours là.",
            None,
        ),
        Notice::VersionLost(name) => bold(name, " : cette version ne s'ouvre pas. Rien n'a changé.", None),
        Notice::NotGoneBack(name, failure) => {
            let text = format!(
                " n'a pas changé : ce qu'il contient n'a pas pu être gardé d'abord. {}",
                why(failure)
            );
            bold(name, &text, None)
        }
    }
}

/// Les copies qui ont résisté à l'effacement. Sur un partage ou un lecteur amovible, ou si la marque n'a pas pu dire que le fichier est
/// parti, rien ne se finit seul : on ne le promet pas.
fn left_here(left: usize, will_finish: bool) -> String {
    let (what, next) = match left {
        1 => ("une copie gardée par kyfTopo reste".to_owned(), "Elle partira"),
        many => (
            format!("{} copies gardées par kyfTopo restent", count(many)),
            "Elles partiront",
        ),
    };
    let next = if will_finish {
        format!(" {next} au prochain lancement.")
    } else {
        String::new()
    };
    format!("{what} sur ce poste.{next}")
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
    if *failure == Failure::Unsure {
        return "Windows ne donne pas ici de quoi le reconnaître à coup sûr : passez par l'Explorateur."
            .to_owned();
    }
    if matches!(failure, Failure::Taken(_)) {
        return "Un onglet l'a déjà ouvert.".to_owned();
    }
    if *failure == Failure::Moving {
        return spaced("Ses versions changent encore de place : réessayez dans un instant.");
    }
    if *failure == Failure::Late {
        return spaced("Le disque tarde à répondre : réessayez dans un instant.");
    }
    if is_too_large(failure) {
        return spaced("Ce schéma dépasse 136 Mo.");
    }
    let text = match failure.cause() {
        Some(Cause::Full) => "Le disque est plein.",
        Some(Cause::Held) => "Un autre programme tient ce fichier.",
        Some(Cause::Refused) => "Windows refuse l'écriture à cet endroit.",
        Some(Cause::Missing) => "Le fichier n'est plus à sa place.",
        Some(Cause::Unreachable) => "Ce dossier ne répond pas.",
        Some(Cause::Changed(_)) => "Le fichier a changé ailleurs.",
        Some(Cause::Exists) => "Ce nom est déjà pris.",
        Some(Cause::ReadOnly) => "Ce fichier est en lecture seule.",
        Some(Cause::RightsLost) => "Écrire ici changerait qui peut ouvrir ce fichier.",
        Some(Cause::Exposed) => "Windows ne protège pas ce fichier, alors qu'il protège ce schéma.",
        Some(Cause::Name) => "Windows n'accepte pas ce nom. Choisissez-en un autre.",
        Some(Cause::Other | Cause::TooLarge) | None => {
            return format!("Cette action a échoué ({}).", failure.code());
        }
    };
    text.to_owned()
}

/// Une question. Échap fait comme « Annuler », ou comme « Rester ».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// Le titre.
    pub title: String,
    /// Le texte.
    pub text: String,
    /// Ses boutons, de gauche à droite.
    pub buttons: Vec<Button>,
    /// Le seul plein : Entrée le presse. Il ne perd rien.
    pub keyboard: Button,
    /// Une ligne dessous.
    pub help: Option<String>,
}

/// Une question d'une autre page.
pub(crate) fn question(title: &str, text: &str, buttons: &[Button], keyboard: Button) -> Asked {
    asked(title, text, buttons, keyboard)
}

fn asked(title: &str, text: &str, buttons: &[Button], keyboard: Button) -> Asked {
    Asked {
        title: spaced(title),
        text: spaced(text),
        buttons: buttons.to_vec(),
        keyboard,
        help: None,
    }
}

/// Fermer perdrait du travail.
pub fn leave(tab: &Tab) -> Asked {
    let (all, short) = (
        [Button::Lose, ELSEWHERE, Button::Stay],
        [Button::Lose, Button::Stay],
    );
    asked(
        &format!("« {} » n'est pas enregistré", tab.name()),
        "Ni le fichier ni le brouillon n'ont pu s'écrire. Si vous fermez, vos derniers changements seront perdus.",
        if exceeds(tab) { &short } else { &all },
        Button::Stay,
    )
}

/// Fermer perdrait ces textes, que le schéma a refusés. `is_stuck` : on vient de demander à les copier, et ils ne le sont pas.
pub fn leave_text(texts: &[&str], is_stuck: bool) -> Asked {
    let many = texts.len() > 1;
    let last = texts.last().map_or_else(String::new, |text| first_line(text));
    let quoted = format!("« {last} »");
    let number = count(texts.len());
    let (title, text) = match (many, is_stuck) {
        (false, false) => (
            "Ce texte n'est pas gardé".to_owned(),
            format!("{quoted} n'est pas dans le schéma. Si vous fermez, il sera perdu."),
        ),
        (true, false) => (
            "Ces textes ne sont pas gardés".to_owned(),
            format!(
                "{number} textes ne sont pas dans le schéma, dont {quoted}. Si vous fermez, ils seront perdus."
            ),
        ),
        (false, true) => (
            TEXT_STUCK.to_owned(),
            format!("{STUCK} {quoted} est toujours là : rien n'est fermé."),
        ),
        (true, true) => (
            "Les textes ne sont pas copiés".to_owned(),
            format!("{STUCK} Ils sont toujours là : rien n'est fermé."),
        ),
    };
    let buttons = [Button::LoseText(many), Button::CopyText(many), Button::TextBack];
    asked(&title, &text, &buttons, Button::TextBack)
}

const TEXT_STUCK: &str = "Le texte n'est pas copié";
const STUCK: &str = "Le presse-papiers ne répond pas.";

/// « Copier » n'a pas pu : le message garde le texte, et son bouton.
pub fn not_copied() -> String {
    format!("{TEXT_STUCK}. {STUCK}")
}

/// Le début d'un texte, cité dans une phrase : sa première ligne écrite.
pub fn first_line(text: &str) -> String {
    let first = text.lines().find(|line| !line.trim().is_empty());
    crate::details::quoted(first.unwrap_or_default().trim())
}

/// Les deux colonnes d'un conflit.
pub const COLUMNS: [&str; 2] = ["La vôtre", "Celle du disque"];

/// Le fichier a changé ailleurs. Les choix ont une ligne chacun, avec [`Button::detail`].
pub fn conflict(tab: &Tab, clock: Clock<'_>) -> Asked {
    let time = tab.keeping().theirs_at();
    let time = time.map_or_else(String::new, |time| format!(" {}", clock.at(time)));
    let choices = [Choice::Beside, Choice::Mine, Choice::Theirs].map(Button::Pick);
    let text = format!(
        "« {} » a été modifié{time}, hors de cette fenêtre. L'enregistrement attend votre choix.",
        tab.name()
    );
    Asked {
        help: Some("Celle que vous ne gardez pas va dans les versions précédentes.".to_owned()),
        ..asked("Ce fichier a changé ailleurs", &text, &choices, choices[0])
    }
}

/// Un fichier porte déjà ce nom.
pub fn replace(path: &Path) -> Asked {
    asked(
        &format!("Remplacer « {} » ?", whole_name(path)),
        "Un fichier porte déjà ce nom. Son contenu ira dans les versions précédentes.",
        &[Button::Replace, Button::Cancel, OTHER_NAME],
        OTHER_NAME,
    )
}

/// La copie d'un schéma chiffré par Windows ne le serait pas, ou son fichier ne l'est pas. Rien n'est encore écrit.
pub fn unprotected(tab: &Tab) -> Asked {
    let buttons = [Button::InClear, Button::Cancel, OTHER_FOLDER];
    if !tab.keeping().asks_for_copy() {
        let text = format!(
            "Windows réserve ce schéma à certaines personnes, mais ne protège pas le fichier « {} ». D'autres personnes pourraient \
             y lire la suite de votre travail.",
            tab.name()
        );
        return asked("Ce fichier n'est pas protégé", &text, &buttons, OTHER_FOLDER);
    }
    asked(
        "La copie ne sera pas protégée",
        &format!(
            "Windows réserve « {} » à certaines personnes. Il ne protégera pas la copie dans ce dossier. D'autres personnes \
             pourraient la lire.",
            tab.name()
        ),
        &buttons,
        OTHER_FOLDER,
    )
}

/// La bulle d'un schéma sans fichier. Elle ne prend pas le clavier.
pub fn no_file(tab: &Tab) -> Banner {
    let once = "Enregistrez-le une fois : la suite s'écrira toute seule.";
    let text = if tab.keeping().has_copy() {
        format!("Un brouillon est gardé sur ce poste. {once}")
    } else {
        once.to_owned()
    };
    Banner {
        title: "Pas encore de fichier".to_owned(),
        text: spaced(&text),
        tone: Tone::Quiet,
        buttons: vec![SAVE],
    }
}

/// Au-dessus des travaux que l'utilisateur a fermés sans fichier, dans l'invite d'un schéma vide.
pub const WITHOUT_FILE: &str = "Ou reprenez un schéma resté sans fichier";

/// Ce que l'on sait du fichier d'un travail à reprendre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Rien : il ne répond pas, ou pas encore.
    Unknown,
    /// Il est comme on l'avait laissé : sa date, et ses équipements.
    Same(Duration, usize),
    /// Il a changé depuis. Le choix se fera dans l'onglet.
    Changed,
    /// Un onglet l'a déjà, et le garde : le travail s'ouvre à côté.
    Open,
}

/// « Supprimer « X » pour de bon ? » : ce qui partirait, et rien d'autre.
pub fn erase(doomed: &Doomed) -> Asked {
    if doomed.is_gone() {
        return clear(doomed);
    }
    let mut parts = vec!["Le fichier".to_owned()];
    parts.extend(copies(doomed));
    let last = parts.pop().unwrap_or_default();
    let what = if parts.is_empty() {
        format!("{last} sera effacé.")
    } else {
        format!("{} et {last} seront effacés de ce poste.", parts.join(", "))
    };
    let unsaved = match (doomed.has_unsaved(), doomed.has_leftover()) {
        (true, false) => " Votre dernier travail n'est pas dans le fichier : il sera perdu aussi.",
        (false, true) => " Un travail à reprendre n'est pas dans le fichier : il sera perdu aussi.",
        (true, true) => {
            " Votre dernier travail et un travail à reprendre ne sont pas dans le fichier : ils seront perdus aussi."
        }
        (false, false) => "",
    };
    let (other, rest) = (other_name(doomed), staying(doomed));
    Asked {
        help: Some(spaced(
            "Un nuage, une sauvegarde ou un disque SSD peuvent en garder une trace : l'application n'y peut rien.",
        )),
        ..asked(
            &format!("Supprimer « {} » pour de bon ?", doomed.name()),
            &format!("{what}{unsaved}{other}{rest} Ce geste ne s'annule pas."),
            &[Button::Erase, Button::Cancel],
            Button::Cancel,
        )
    }
}

/// Le fichier n'est plus à sa place : il ne reste à effacer que ce que ce poste en garde.
fn clear(doomed: &Doomed) -> Asked {
    let mut parts = copies(doomed);
    // Sa ligne n'est la copie de rien. Un onglet, si.
    let dearest = if parts.is_empty() && !doomed.is_open() {
        ""
    } else {
        " Ce sont peut-être les dernières copies de ce schéma."
    };
    let last = parts.pop();
    let what = match last {
        None => "Sa ligne quittera la liste des schémas récents.".to_owned(),
        Some(last) => {
            let is_male = doomed.has_draft();
            let verb = match (parts.is_empty() && doomed.versions() < 2, is_male) {
                (true, true) => "sera effacé",
                (true, false) => "sera effacée",
                (false, true) => "seront effacés",
                (false, false) => "seront effacées",
            };
            let all = if parts.is_empty() {
                last
            } else {
                format!("{} et {last}", parts.join(", "))
            };
            format!("{} {verb} de ce poste.", capital(&all))
        }
    };
    let unsaved = match (doomed.has_unsaved(), doomed.has_leftover()) {
        (true, false) => " Votre dernier travail sera perdu aussi.",
        (false, true) => " Un travail à reprendre sera perdu aussi.",
        (true, true) => " Votre dernier travail et un travail à reprendre seront perdus aussi.",
        (false, false) => "",
    };
    let rest = staying(doomed);
    Asked {
        help: Some("S'il est à la Corbeille ou dans un autre dossier, le fichier y reste.".to_owned()),
        ..asked(
            &format!("Effacer ce que ce poste garde de « {} » ?", doomed.name()),
            &format!(
                "Le fichier n'est plus à sa place. {what}{unsaved}{rest}{dearest} Ce geste ne s'annule pas."
            ),
            &[Button::EraseKept, Button::Cancel],
            Button::Cancel,
        )
    }
}

/// Ce que ce poste garde d'un schéma, en plus de son fichier.
fn copies(doomed: &Doomed) -> Vec<String> {
    let mut parts = Vec::new();
    match doomed.versions() {
        0 => {}
        1 => parts.push("sa version".to_owned()),
        many => parts.push(format!("ses {} versions", count(many))),
    }
    parts.extend(doomed.has_draft().then(|| "son brouillon".to_owned()));
    parts.extend(doomed.has_preview().then(|| "sa vignette".to_owned()));
    parts
}

/// Les copies qui restent, et l'onglet qui se ferme.
fn staying(doomed: &Doomed) -> String {
    let unreadable = match doomed.unreadable() {
        0 => String::new(),
        1 => " Une copie illisible reste sur ce poste.".to_owned(),
        many => format!(" {} copies illisibles restent sur ce poste.", count(many)),
    };
    let tab = if doomed.is_open() {
        " Son onglet sera fermé."
    } else {
        ""
    };
    format!("{unreadable}{tab}")
}

fn other_name(doomed: &Doomed) -> &'static str {
    if doomed.has_other_name() {
        " Ce fichier existe aussi sous un autre nom : son contenu restera."
    } else {
        ""
    }
}

/// Pas de Corbeille où est ce fichier.
pub fn no_bin(doomed: &Doomed) -> Asked {
    let place = if doomed.is_far() {
        "sur un dossier partagé"
    } else {
        "à un endroit sans Corbeille"
    };
    let kept = if doomed.has_leftover() {
        "ses versions et son brouillon restent"
    } else {
        "ses versions restent"
    };
    Asked {
        help: Some(format!("Si vous l'effacez, {kept} sur ce poste.")),
        ..asked(
            "Pas de Corbeille à cet endroit",
            &format!(
                "« {} » est {place} : Windows l'effacerait tout de suite. Rien n'a été supprimé.{}",
                doomed.name(),
                other_name(doomed)
            ),
            &[Button::EraseFile, Button::KeepFile],
            Button::KeepFile,
        )
    }
}

/// Au-dessus du plan, pendant qu'on regarde une version.
pub fn viewing(version: &Past, clock: Clock<'_>) -> Banner {
    Banner {
        title: format!("Version {}", of(&clock.when(version.taken))),
        text: "Vous regardez, rien n'est changé.".to_owned(),
        tone: Tone::Quiet,
        buttons: vec![Button::OpenBeside, Button::GoBack],
    }
}

/// Sous la date d'une version : pourquoi elle est gardée, ou ses équipements. Vide tant qu'ils ne sont pas comptés.
pub fn version_line(version: &Past) -> String {
    let why = match version.reason {
        Some(Reason::Opened) => "À l'ouverture",
        Some(Reason::SetAside) => "Écartée lors d'un choix",
        Some(Reason::GoingBack) => "Avant un retour à une version",
        Some(Reason::Removing) => "Avant la mise à la Corbeille",
        Some(Reason::Working) | None => return version.devices.map_or_else(String::new, devices_of),
    };
    why.to_owned()
}

/// Au pied du panneau des versions. `count` : combien s'en gardent.
pub fn kept_versions(count: usize) -> String {
    if count == crate::settings::ALL_KEPT {
        return spaced(
            "Gardées sur ce poste, même sans le fichier : toutes, tant que leur nombre n'est pas choisi dans les paramètres.",
        );
    }
    spaced(&format!(
        "Gardées sur ce poste, même sans le fichier : les {count} dernières, puis une par jour pendant 30 jours. Environ 500\u{a0}Mo au \
         plus, tous schémas réunis."
    ))
}

/// Un travail à reprendre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumed {
    /// Son nom.
    pub name: String,
    /// « Votre travail : 14 h 32 · 13 équipements ».
    pub yours: String,
    /// « Le fichier : 14 h 10 · 12 équipements », et sa force. En ambre : il a changé.
    pub file: Option<(String, Tone)>,
    /// Les choix de sa ligne, le premier déjà pris. Aucun si le choix se fera dans son onglet.
    pub choices: Vec<Button>,
}

/// La question « Reprendre votre travail ? ».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    /// Le titre, le texte et les boutons.
    pub asked: Asked,
    /// Les travaux, dans l'ordre donné.
    pub lines: Vec<Resumed>,
}

/// « Reprendre votre travail ? », pour ces travaux-là. Un seul : ses trois choix sont les boutons. Plusieurs : un choix par ligne, puis
/// « Continuer ».
pub fn resume(all: &[(&Leftover, Origin)], clock: Clock<'_>) -> Resume {
    let line = |(left, origin): &(&Leftover, Origin)| {
        let written = Duration::from_secs(left.note.written);
        let sized = |time, devices| format!("{} · {}", clock.when(time), devices_of(devices));
        let file = match origin {
            Origin::Unknown => None,
            Origin::Same(time, devices) => {
                Some((format!("Le fichier : {}", sized(*time, *devices)), Tone::Quiet))
            }
            Origin::Changed => Some((
                "Le fichier a changé depuis. Vous choisirez dans son onglet.".to_owned(),
                Tone::Warning,
            )),
            Origin::Open => Some((
                "Le fichier est déjà ouvert dans un onglet.".to_owned(),
                Tone::Quiet,
            )),
        };
        let choices = match origin {
            _ if all.len() == 1 => Vec::new(),
            Origin::Changed => Vec::new(),
            Origin::Open => vec![Button::Both, Button::SetAside],
            Origin::Unknown | Origin::Same(..) => vec![Button::Resume, Button::Both, Button::SetAside],
        };
        let devices = left.session.document().devices().len();
        Resumed {
            name: left.note.name.clone(),
            yours: spaced(&format!("Votre travail : {}", sized(written, devices))),
            file: file.map(|(text, tone)| (spaced(&text), tone)),
            choices,
        }
    };
    let (what, place) = match all {
        [(left, _)] => (format!("« {} »", left.note.name), "le fichier"),
        _ => (format!("{} schémas", count(all.len())), "leurs fichiers"),
    };
    // L'utilisateur en a fermé un lui-même : rien ne s'est arrêté tout seul.
    let text = if all.iter().any(|(left, _)| left.note.closed) {
        format!("Votre dernier travail sur {what} n'est pas dans {place}.")
    } else {
        format!("L'application s'est arrêtée avant d'enregistrer {what}.")
    };
    let (buttons, keyboard): (&[Button], _) = match all {
        [(_, Origin::Open)] => (&[Button::SetAside, Button::Both], Button::Both),
        [_] => (&[Button::SetAside, Button::Both, Button::Resume], Button::Resume),
        _ => (&[Button::Continue], Button::Continue),
    };
    Resume {
        asked: Asked {
            help: Some("Écarté, votre travail reste dans les versions précédentes.".to_owned()),
            ..asked("Reprendre votre travail ?", &text, buttons, keyboard)
        },
        lines: all.iter().map(line).collect(),
    }
}

/// « Hier à 17 h 05 · 6 équipements », pour un travail resté sans fichier : sous [`WITHOUT_FILE`].
pub fn waiting(left: &Leftover, clock: Clock<'_>) -> String {
    let written = clock.when(Duration::from_secs(left.note.written));
    let mut letters = written.chars();
    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
    let devices = devices_of(left.session.document().devices().len());
    format!("{first}{} · {devices}", letters.as_str())
}

/// La première ligne du groupe « Fichier » qui enregistre. Les points disent qu'une question suit.
pub fn save_line(tab: &Tab) -> &'static str {
    if tab.keeping().path().is_some() {
        "Enregistrer"
    } else {
        "Enregistrer…"
    }
}

/// La seconde : ailleurs, ou sous un autre nom. Un schéma en lecture seule ne peut que se copier.
pub fn save_as_line(tab: &Tab, now: Duration) -> &'static str {
    if matches!(tab.state(now), State::ReadOnly(_)) {
        "Enregistrer une copie…"
    } else {
        "Enregistrer sous…"
    }
}

/// Le reste du groupe « Fichier ».
pub const VERSIONS: &str = "Versions précédentes…";
/// Le nom du menu d'un onglet, pour un lecteur d'écran. Sa première ligne est [`Button::Close`], la troisième « Rouvrir le dernier
/// fermé », dans la table des raccourcis.
pub const TAB_MENU: &str = "Menu de l'onglet";
/// Sa deuxième ligne.
pub const CLOSE_OTHERS: &str = "Fermer les autres";
/// Une ligne du même menu.
pub const COPY_PATH: &str = "Copier le chemin";
/// La dernière.
pub const REVEAL: &str = "Ouvrir son dossier";
/// Le message après [`COPY_PATH`].
pub const PATH_COPIED: &str = "Chemin copié.";
/// Le titre de la liste des onglets qui n'ont pas la place de se montrer.
pub const OTHERS: &str = "Les autres fichiers ouverts";
/// Sur le plan, pendant qu'un fichier est tenu au-dessus.
pub const DROP: &str = "Déposez pour ouvrir";

/// Le bouton de cette liste, pour un lecteur d'écran. `has_trouble` : l'un d'eux a un ennui.
pub fn others(number: usize, has_trouble: bool) -> String {
    let text = match (number, has_trouble) {
        (1, false) => "1 autre fichier ouvert".to_owned(),
        (1, true) => "1 autre fichier ouvert, à regarder".to_owned(),
        (_, false) => format!("{} autres fichiers ouverts", count(number)),
        (_, true) => format!("{} autres fichiers ouverts, dont un à regarder", count(number)),
    };
    spaced(&text)
}

/// La croix d'un onglet, pour un lecteur d'écran.
pub fn close_tab(tab: &Tab) -> String {
    spaced(&format!("Fermer « {} »", tab.name()))
}

/// [`Button::OpenSpare`] d'une ligne parmi d'autres, pour un lecteur d'écran.
pub fn open_spare(refused: &Refused) -> String {
    format!("Ouvrir la version gardée de {}", refused.name)
}

/// « 21 équipements ».
pub(crate) fn devices_of(number: usize) -> String {
    let word = if number == 1 {
        "équipement"
    } else {
        "équipements"
    };
    format!("{} {word}", count(number))
}

fn whole_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Un fichier qui ne s'ouvre pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Le titre.
    pub title: String,
    /// Pourquoi, et ce qu'on peut faire : un ou deux paragraphes.
    pub text: Vec<String>,
    /// La carte de la version gardée sur ce poste : son titre, sa date et sa taille, et ce qui se passera.
    pub spare: Option<[String; 3]>,
    /// Ses boutons, de gauche à droite. Le dernier est plein et a le clavier.
    pub buttons: Vec<Button>,
}

/// Le refus d'un fichier. Il n'a pas été changé.
pub fn refusal(path: &Path, refused: &NotOpened, clock: Clock<'_>) -> Refusal {
    let name = shown_name(path);
    let title = format!("« {name} » ne s'ouvre pas");
    let mut button = Some(Button::Open);
    let (mut spare, mut second) = (None, None);
    let text = match &refused.why {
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
        Unopened::Format(error) if limit(error).is_some() => {
            button = None;
            limit(error).unwrap_or_default()
        }
        Unopened::Storage(error) => match error.cause {
            Cause::Unreachable => {
                button = Some(Button::Retry);
                "Le dossier de ce fichier ne répond pas. Rebranchez le disque ou le partage, puis réessayez."
                    .to_owned()
            }
            Cause::Refused => "Windows ne vous laisse pas lire ce fichier.".to_owned(),
            Cause::Missing => {
                "Le fichier n'est plus à sa place. Il a pu être déplacé, renommé ou supprimé.".to_owned()
            }
            Cause::Held => {
                button = Some(Button::Retry);
                "Un autre programme tient ce fichier. Fermez ce programme, puis réessayez.".to_owned()
            }
            Cause::TooLarge => {
                button = None;
                TOO_LARGE.to_owned()
            }
            _ => format!("Windows n'a pas pu le lire ({}).", error.code()),
        },
        Unopened::Format(_) | Unopened::Crash => {
            if let Some(kept) = &refused.spare {
                button = Some(Button::OpenSpare);
                let when = capital(&clock.at(kept.taken));
                let devices = kept.session.document().devices().len();
                spare = Some([
                    "Une version est gardée sur ce poste".to_owned(),
                    format!("{when} · {}", devices_of(devices)),
                    "Elle s'ouvre à côté, sans fichier. L'original reste où il est.".to_owned(),
                ]);
            } else {
                second = Some(
                    "Ce poste n'en garde aucune version. Cherchez une copie : dans la Corbeille, une sauvegarde, ou \
                     l'historique de votre dossier synchronisé.",
                );
            }
            "Le fichier est abîmé ou incomplet. Il n'a pas été changé.".to_owned()
        }
    };
    let text = [Some(&*text), second].into_iter().flatten().map(spaced);
    Refusal {
        title: spaced(&title),
        text: text.collect(),
        spare,
        buttons: [Some(Button::Close), button].into_iter().flatten().collect(),
    }
}

const TOO_LARGE: &str = "Il dépasse ce que kyfTopo accepte : 136 Mo au plus.";

fn drawing(foreign: Foreign) -> &'static str {
    match foreign {
        Foreign::KyfRev => "Un schéma de kyfRev. Il s'importe avec « Importer un schéma… ».",
        Foreign::DrawIo => "Un dessin de draw.io. Il s'importe avec « Importer un schéma… ».",
        Foreign::Visio => "Un dessin Visio. Il s'importe avec « Importer un schéma… ».",
        Foreign::Locked => "Un fichier protégé : Office a chiffré son contenu.",
    }
}

/// Un schéma plus grand que permis : dit la limite.
fn limit(error: &FormatError) -> Option<String> {
    let most = |counted: Counted| {
        let what = match counted {
            Counted::Devices => "équipements",
            Counted::Links => "câbles",
            Counted::Aggregates => "agrégats",
            Counted::Interfaces => "ports",
            Counted::Waypoints => "points de passage",
            Counted::Pages => "pages",
            Counted::Presences => "équipements, comptés sur chaque page,",
            Counted::Traces => "tracés de câbles hors de leur page",
            Counted::Areas => "zones",
            Counted::Notes => "textes et notes",
            Counted::Relations => "relations",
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
            "pages" => most(Counted::Pages),
            "areas" => most(Counted::Areas),
            "notes" => most(Counted::Notes),
            "relations" => most(Counted::Relations),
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
    /// Chaque fichier.
    pub lines: Vec<Refused>,
    /// Le bouton de la fenêtre, plein : il a le clavier.
    pub button: Button,
}

/// Un des fichiers qui ne s'ouvrent pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// Son nom entier, avec son extension : ici, elle aide à le reconnaître.
    pub name: String,
    /// Pourquoi.
    pub text: String,
    /// « Ouvrir cette version », si ce poste en garde une.
    pub button: Option<Button>,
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
                | FormatError::Encrypted => refusal(path, refused, clock).text.join(" "),
                error => limit(error).unwrap_or_else(|| "Abîmé ou incomplet.".to_owned()),
            },
            (Unopened::Storage(_), None) => refusal(path, refused, clock).text.join(" "),
        };
        Refused {
            name: whole_name(path),
            text: spaced(&text),
            button: refused.spare.as_ref().map(|_| Button::OpenSpare),
        }
    };
    Refusals {
        title: spaced(&title),
        text: spaced(&text),
        lines: all.iter().map(line).collect(),
        button: Button::Close,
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

    /// L'en-tête n'a que la place de [`SHORT`] : un autre jour y perd son heure, et une autre année son jour.
    #[test]
    fn la_date_de_l_en_tete_est_courte() {
        let said = [100, 99, 87, 70, 1].map(|days| clock().short(DAY * days));
        let wanted = ["à 14 h 05", "hier", "le 18 déc.", "le 1er déc.", "en 2025"];
        assert_eq!(said.map(|said| said.replace(['\u{a0}', '\u{202f}'], " ")), wanted);
        let longest = SHORT
            .map(|text| text.chars().count())
            .into_iter()
            .max()
            .unwrap_or(0);
        for month in 1..=12 {
            let then = Moment {
                month,
                day: 30,
                ..local(DAY * 100)
            };
            let said = format!("Enregistré le {}", clock().date(then));
            assert!(said.chars().count() <= longest, "{said}");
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
            limit.text.concat(),
            format!(
                "Il dépasse ce que kyfTopo accepte\u{a0}: {} équipements au plus.",
                count(20_000)
            )
        );
        assert_eq!(limit.buttons, [Button::Close]);
        let damaged = said(Unopened::Format(FormatError::Damaged));
        assert_eq!(
            damaged.text[0],
            "Le fichier est abîmé ou incomplet. Il n'a pas été changé."
        );
        assert!(damaged.text[1].starts_with("Ce poste n'en garde aucune version."));
        assert_eq!(damaged.buttons, [Button::Close, Button::Open]);
        let disk = |cause| {
            said(Unopened::Storage(kyf_storage::StorageError {
                cause,
                step: kyf_storage::Step::Read,
                system: None,
            }))
        };
        assert_eq!(disk(Cause::Held).buttons, [Button::Close, Button::Retry]);
        assert_eq!(disk(Cause::Missing).buttons, [Button::Close, Button::Open]);
        assert_eq!(disk(Cause::TooLarge).buttons, [Button::Close]);
        let mut kept = refused(Unopened::Crash);
        kept.spare = Some(spare());
        let kept = refusal(path, &kept, clock());
        assert_eq!(kept.text, [damaged.text[0].clone()]);
        assert_eq!(
            kept.spare.unwrap()[2],
            "Elle s'ouvre à côté, sans fichier. L'original reste où il est."
        );
        assert_eq!(kept.buttons, [Button::Close, Button::OpenSpare]);
    }

    fn spare() -> crate::files::Spare {
        crate::files::Spare {
            session: crate::session::Session::new(crate::samples::siege().unwrap()),
            secrecy: kyf_storage::Secrecy::Ordinary,
            taken: DAY * 99,
        }
    }

    /// Entrée ne perd jamais rien, et un bouton dangereux n'est jamais seul.
    #[test]
    fn le_clavier_ne_perd_jamais_rien() {
        let mut tabs = crate::tabs::Tabs::new();
        tabs.add(Duration::ZERO);
        let tab = tabs.shown().unwrap();
        let note = crate::files::Note {
            name: "Réseau du siège".to_owned(),
            written: 100 * 86_400,
            ..crate::files::Note::default()
        };
        let left = Leftover {
            id: crate::files::LeftoverId(1),
            note,
            session: crate::session::Session::new(crate::samples::siege().unwrap()),
            secrecy: kyf_storage::Secrecy::Ordinary,
        };
        let one = resume(&[(&left, Origin::Same(DAY * 99, 12))], clock());
        let many = resume(&[(&left, Origin::Unknown), (&left, Origin::Changed)], clock());
        let open = resume(&[(&left, Origin::Open)], clock());
        assert_eq!((open.asked.buttons.len(), open.asked.keyboard), (2, Button::Both));
        let two = resume(&[(&left, Origin::Open), (&left, Origin::Unknown)], clock());
        assert_eq!(two.lines[0].choices, [Button::Both, Button::SetAside]);
        assert!(waiting(&left, clock()).contains(" · "));
        assert_eq!(
            one.asked.text,
            "L'application s'est arrêtée avant d'enregistrer «\u{a0}Réseau du siège\u{a0}»."
        );
        assert_eq!(
            many.asked.text,
            "L'application s'est arrêtée avant d'enregistrer 2 schémas."
        );
        // Fermé exprès : rien ne s'est arrêté tout seul.
        let closed = Leftover {
            id: crate::files::LeftoverId(2),
            note: crate::files::Note {
                closed: true,
                ..left.note.clone()
            },
            session: crate::session::Session::new(crate::samples::siege().unwrap()),
            secrecy: kyf_storage::Secrecy::Ordinary,
        };
        let text = |all: &[&Leftover]| {
            let all: Vec<_> = all.iter().map(|left| (*left, Origin::Unknown)).collect();
            resume(&all, clock()).asked.text
        };
        assert_eq!(
            text(&[&closed]),
            "Votre dernier travail sur «\u{a0}Réseau du siège\u{a0}» n'est pas dans le fichier."
        );
        for all in [[&closed, &closed], [&left, &closed]] {
            assert_eq!(
                text(&all),
                "Votre dernier travail sur 2 schémas n'est pas dans leurs fichiers."
            );
        }
        assert!(one.lines[0].choices.is_empty());
        assert_eq!(many.lines[0].choices[0], Button::Resume);
        assert!(many.lines[1].choices.is_empty());
        let devices = devices_of(left.session.document().devices().len());
        assert_eq!(
            one.lines[0].yours,
            format!("Votre travail\u{a0}: 14\u{a0}h\u{a0}05 · {devices}")
        );
        for asked in [
            leave(tab),
            leave_text(&["Accès"], false),
            leave_text(&["Accès"], true),
            leave_text(&["Accès", "Câbles"], false),
            conflict(tab, clock()),
            replace(Path::new("/s/X.kyftopo")),
            unprotected(tab),
            one.asked,
            many.asked,
        ] {
            assert!(!asked.keyboard.is_dangerous(), "{}", asked.title);
            assert!(asked.buttons.contains(&asked.keyboard), "{}", asked.title);
            // Le dangereux est à gauche.
            let first = asked.buttons.iter().rposition(|button| button.is_dangerous());
            assert!(first.is_none_or(|rank| rank == 0), "{}", asked.title);
        }
    }

    #[test]
    fn un_nom_se_dit_en_gras_et_en_tete() {
        let name = || "Lab".to_owned();
        let file = crate::files::RecentId::of(Path::new("Lab"));
        let lost = |away: Option<&str>, is_open, is_kept| Notice::LostFile {
            name: name(),
            away: away.map(str::to_owned),
            is_open,
            is_kept,
        };
        for one in [
            Notice::Saved(name()),
            Notice::Reloaded(name()),
            Notice::TakenBy(name()),
            lost(None, true, true),
            Notice::AlreadyOpen(name()),
            Notice::VersionsStayed(name(), false, file),
            Notice::VersionsStayed(name(), true, file),
            Notice::Blocked(name()),
            Notice::InClear(name()),
            Notice::Failed(name(), Failure::Crash),
            Notice::ClosedUnsaved(name(), Failure::Crash),
            Notice::NotSetAside(name(), Failure::Crash),
            Notice::Recycled(name(), true),
            Notice::NotRecycled(name(), true),
            Notice::OpenElsewhere(name()),
            Notice::NotRemoved(name(), Failure::Unsure),
            Notice::EraseCut(name(), file),
            Notice::Cleared(name()),
            Notice::PartlyErased(name(), 2, true),
            Notice::PartlyCleared(name(), 1, false),
        ] {
            let said = notice(&one);
            assert_eq!(said.name.as_deref(), Some("«\u{a0}Lab\u{a0}»"));
            assert!(said.text.starts_with(char::is_whitespace), "{}", said.text);
        }
        let away = notice(&lost(Some("Lab (reprise)"), true, true));
        assert_eq!(away.name.as_deref(), Some("«\u{a0}Lab (reprise)\u{a0}»"));
        let lost = |is_open, is_kept| notice(&lost(None, is_open, is_kept)).text;
        assert_eq!(
            [away.text, lost(true, true), lost(true, false), lost(false, true)],
            [
                " n'a plus de fichier\u{a0}: son brouillon est gardé. «\u{a0}Lab\u{a0}» est déjà ouvert dans un autre onglet.",
                " est déjà ouvert dans un autre onglet. Ce travail-ci n'a plus de fichier\u{a0}: son brouillon est gardé.",
                " est déjà ouvert dans un autre onglet. Ce travail-ci n'a plus de fichier\u{a0}: enregistrez-le sous un autre nom.",
                " était ouvert dans un autre onglet. Ce travail-ci n'a plus de fichier\u{a0}: son brouillon est gardé.",
            ]
        );
        let stayed = |was_open| notice(&Notice::VersionsStayed(name(), was_open, file)).text;
        assert_eq!(
            [stayed(false), stayed(true)],
            [
                " est retrouvé. Ses versions précédentes sont restées à l'ancienne place.",
                " était déjà ouvert. Voici son onglet. Ses versions précédentes sont restées à l'ancienne place.",
            ]
        );
        assert_eq!(
            why(&Failure::Format(FormatError::Model(ModelError::TooLarge))),
            "Ce schéma dépasse 136 Mo."
        );
    }

    #[test]
    fn plusieurs_refus_se_disent_ensemble() {
        let visio = (
            PathBuf::from("/s/Baie.vsdx"),
            refused(Unopened::Foreign(Foreign::Visio)),
        );
        let mut lab = (PathBuf::from("/s/Lab.kyftopo"), refused(Unopened::Crash));
        lab.1.spare = Some(spare());
        let said = refusals(&[visio, lab], 5, clock());
        assert_eq!(said.title, "2 fichiers sur 5 ne s'ouvrent pas");
        assert_eq!(said.text, "Les 3 autres sont dans leurs onglets.");
        assert_eq!(
            said.lines[0].text,
            "Un dessin Visio. Il s'importe avec «\u{a0}Importer un schéma…\u{a0}»."
        );
        assert_eq!(
            said.lines[1].text,
            "Abîmé ou incomplet. Version gardée\u{a0}: hier à 14\u{a0}h\u{a0}05."
        );
        assert_eq!(said.lines[1].name, "Lab.kyftopo");
        assert_eq!(
            (said.lines[0].button, said.lines[1].button),
            (None, Some(Button::OpenSpare))
        );
    }
}
