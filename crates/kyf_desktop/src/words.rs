//! Des phrases qui attendent leur place dans [`kyf_app::file_texts`] : les boutons des questions, la reprise après un arrêt et l'invite
//! d'un schéma vide. Aucune n'est écrite ailleurs dans la fenêtre.

use kyf_app::file_texts::{self, Clock, Tone};
use kyf_app::files::Leftover;
use kyf_app::tabs::{Choice, Tab};
use std::path::Path;
use std::time::Duration;

/// Un bouton d'un bandeau, d'une question ou d'un message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Celui d'un bandeau, d'un message ou d'un refus.
    Usual(file_texts::Button),
    /// Fermer cette fenêtre-là. Rien d'autre ne se passe.
    Close,
    /// « Annuler » : rien n'est écrit. Échap fait pareil.
    Cancel,
    /// Ouvrir la version gardée, à côté.
    OpenSpare,
    /// Remplacer le fichier.
    Replace,
    /// Fermer, et perdre ce qui n'est écrit nulle part.
    Lose,
    /// Ne rien fermer.
    Stay,
    /// L'une des deux versions, ou plus tard.
    Pick(Choice),
    /// Reprendre ce travail, à la place du fichier.
    Resume,
    /// L'ouvrir à côté du fichier.
    Both,
    /// Le mettre dans les versions précédentes.
    SetAside,
    /// Faire ce qui est choisi sur chaque ligne.
    Continue,
}

const ELSEWHERE: Button = Button::Usual(file_texts::Button::SaveAs("Enregistrer ailleurs…"));
const OTHER_NAME: Button = Button::Usual(file_texts::Button::SaveAs("Choisir un autre nom…"));

impl Button {
    /// Son texte.
    pub fn text(self) -> &'static str {
        match self {
            Self::Usual(button) => button.text(),
            Self::Close => "Fermer",
            Self::Cancel => "Annuler",
            Self::OpenSpare => "Ouvrir cette version",
            Self::Replace => "Remplacer",
            Self::Lose => "Fermer sans garder",
            Self::Stay => "Rester",
            Self::Pick(Choice::Beside) => "Enregistrer la mienne à côté",
            Self::Pick(Choice::Mine) => "Garder la mienne",
            Self::Pick(Choice::Theirs) => "Prendre celle du disque",
            Self::Pick(Choice::Later) => "Plus tard",
            Self::Pick(Choice::Again) => "Choisir…",
            Self::Resume => "Reprendre",
            Self::Both => "Voir les deux",
            Self::SetAside => "Écarter",
            Self::Continue => "Continuer",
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

    /// Vrai s'il ne doit jamais être celui par défaut : il perd du travail ou remplace un fichier.
    pub fn is_dangerous(self) -> bool {
        matches!(self, Self::Replace | Self::Lose)
    }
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

fn asked(text: file_texts::Asked, buttons: &[Button], keyboard: Button) -> Asked {
    Asked {
        title: text.title,
        text: text.text,
        buttons: buttons.to_vec(),
        keyboard,
        help: None,
    }
}

/// Fermer perdrait du travail.
pub fn leave(tab: &Tab) -> Asked {
    let buttons = [Button::Lose, ELSEWHERE, Button::Stay];
    asked(file_texts::leave(&tab.name()), &buttons, Button::Stay)
}

/// Le fichier a changé ailleurs. Les choix ont une ligne chacun, avec [`Button::detail`].
pub fn conflict(tab: &Tab, clock: Clock<'_>) -> Asked {
    let choices = [Choice::Beside, Choice::Mine, Choice::Theirs].map(Button::Pick);
    Asked {
        help: Some("Celle que vous ne gardez pas va dans les versions précédentes.".to_owned()),
        ..asked(file_texts::conflict(tab, clock), &choices, choices[0])
    }
}

/// Un autre fichier porte déjà ce nom.
pub fn replace(path: &Path) -> Asked {
    let buttons = [Button::Replace, Button::Cancel, OTHER_NAME];
    asked(file_texts::replace(path), &buttons, OTHER_NAME)
}

/// Dans la bulle d'un schéma sans fichier.
pub const SAVE: &str = "Enregistrer…";
/// L'invite d'un schéma vide : ce qui viendra, les modèles, puis les fichiers.
pub const DESCRIBE: &str = "Décrire le réseau en une phrase…";
/// Au-dessus des modèles.
pub const MODELS: &str = "Ou partez d'un modèle";
/// Choisir un fichier.
pub const OPEN: &str = "Ouvrir…";
/// Lire un fichier d'un autre programme.
pub const IMPORT: &str = "Importer…";
/// Au-dessus des travaux que l'utilisateur a fermés sans fichier, dans l'invite d'un schéma vide.
pub const WITHOUT_FILE: &str = "Ou reprenez un schéma resté sans fichier";

/// Ce que l'on sait du fichier d'un travail à reprendre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Rien : il ne répond pas, ou pas encore.
    Unknown,
    /// Un onglet l'a déjà.
    Open,
}

/// Un travail à reprendre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumed {
    /// Son nom.
    pub name: String,
    /// « Votre travail : 14 h 32 · 13 équipements ».
    pub yours: String,
    /// Ce que l'on sait du fichier, et sa force. En ambre : il a changé.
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

/// « Reprendre votre travail ? », pour ces travaux-là. Un seul : ses choix sont les boutons. Plusieurs : un choix par ligne, puis
/// « Continuer ». Un fichier déjà ouvert garde son onglet : son travail s'ouvre à côté.
pub fn resume(all: &[(&Leftover, Origin)], clock: Clock<'_>) -> Resume {
    let line = |(left, origin): &(&Leftover, Origin)| {
        let written = clock.when(Duration::from_secs(left.note.written));
        let is_open = *origin == Origin::Open;
        let open = "Le fichier est déjà ouvert dans un onglet.";
        let choices: &[Button] = match (all.len(), is_open) {
            (1, _) => &[],
            (_, true) => &[Button::Both, Button::SetAside],
            (_, false) => &[Button::Resume, Button::Both, Button::SetAside],
        };
        Resumed {
            name: left.note.name.clone(),
            yours: spaced(&format!("Votre travail : {written} · {}", devices(left))),
            file: is_open.then(|| (open.to_owned(), Tone::Quiet)),
            choices: choices.to_vec(),
        }
    };
    let what = match all {
        [(left, _)] => format!("« {} »", left.note.name),
        _ => format!("{} schémas", all.len()),
    };
    let (buttons, keyboard): (&[Button], _) = match all {
        [(_, Origin::Open)] => (&[Button::SetAside, Button::Both], Button::Both),
        [_] => (&[Button::SetAside, Button::Both, Button::Resume], Button::Resume),
        _ => (&[Button::Continue], Button::Continue),
    };
    Resume {
        asked: Asked {
            title: spaced("Reprendre votre travail ?"),
            text: spaced(&format!(
                "L'application s'est arrêtée avant d'enregistrer {what}."
            )),
            buttons: buttons.to_vec(),
            keyboard,
            help: Some("Écarté, votre travail reste dans les versions précédentes.".to_owned()),
        },
        lines: all.iter().map(line).collect(),
    }
}

/// « Hier à 17 h 05 · 6 équipements », pour un travail resté sans fichier.
pub fn waiting(left: &Leftover, clock: Clock<'_>) -> String {
    let written = clock.when(Duration::from_secs(left.note.written));
    let mut letters = written.chars();
    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
    format!("{first}{} · {}", letters.as_str(), devices(left))
}

fn devices(left: &Leftover) -> String {
    match left.session.document().devices().len() {
        1 => "1\u{a0}équipement".to_owned(),
        count => format!("{count}\u{a0}équipements"),
    }
}

/// Les espaces qui ne se coupent pas : dans les guillemets, et devant une ponctuation double.
fn spaced(text: &str) -> String {
    let mut text = text.replace("« ", "«\u{a0}").replace(" »", "\u{a0}»");
    for mark in [":", "?"] {
        text = text.replace(&format!(" {mark}"), &format!("\u{a0}{mark}"));
    }
    text
}
