//! Ce que l'application dit des textes et des notes.

use crate::texts::{Notice, count, plain};
use kyf_edit::Refusal;
use kyf_model::{Document, MAX_NOTE, Note, NoteKind, many_lines};
use kyf_scene::note::NoteLook;

/// Ce que l'on pose, dans l'ordre du menu : un texte, puis les trois notes.
pub const KINDS: [NoteKind; 4] = [
    NoteKind::Text,
    NoteKind::Info,
    NoteKind::Warning,
    NoteKind::Routing,
];
/// Le bouton.
pub const NAME: &str = "Texte";
/// Le titre du menu, puis celui des trois notes.
pub const WRITE: &str = "Écrire sur le plan";
/// Voir [`WRITE`].
pub const GROUND: &str = "Note, sur un fond";
/// Le choix de la sorte d'une note posée.
pub const KIND: &str = "Sorte de texte";
/// Reprendre son texte.
pub const EDIT: &str = "Écrire";
/// Le champ où il s'écrit, pour le lecteur d'écran.
pub const FIELD: &str = "Texte de la note. Ctrl+Entrée pour terminer, Échap pour renoncer.";
/// Le nom d'une note sans texte.
const EMPTY: &str = "Note vide";
/// Signes restants à partir desquels on les compte.
const LOW: usize = 200;
/// Ce qu'en garde un titre ou une ligne, au plus.
const TITLE: usize = 40;
/// Ce qu'en dit le lecteur d'écran d'un coup, au plus.
const SPOKEN: usize = 400;

/// Ce qu'un fichier peut avoir à côté des notes, et que le plan ne dessine pas encore.
pub(crate) const UNDRAWN: &str = "formes, flèches et images";

/// Vrai si ce schéma en a.
pub(crate) fn are_undrawn(document: &Document) -> bool {
    let mut notes = document.notes().iter();
    notes.any(|note| kyf_layout::note_look(note.kind).is_none())
}

/// Le nom d'une sorte.
pub fn kind(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Text => "Texte",
        NoteKind::Note => "Note",
        NoteKind::Info => "Info",
        NoteKind::Warning => "Attention",
        NoteKind::Routing => "Routage",
        NoteKind::Rectangle => "Rectangle",
        NoteKind::Ellipse => "Ellipse",
        NoteKind::Cloud => "Nuage",
        NoteKind::Cylinder => "Cylindre",
        NoteKind::Arrow => "Flèche",
        NoteKind::Image => "Image",
    }
}

/// « Texte », ou « Note : attention ».
pub fn kind_of(own: NoteKind) -> String {
    match own {
        NoteKind::Info | NoteKind::Warning | NoteKind::Routing => {
            format!("Note : {}", kind(own).to_lowercase())
        }
        _ => kind(own).to_owned(),
    }
}

/// Le dessin d'une sorte que l'on pose.
pub fn look(kind: NoteKind) -> NoteLook {
    kyf_layout::note_look(kind).unwrap_or(NoteLook::Text)
}

/// Ce qui se fait de l'outil en main.
pub fn armed(own: NoteKind) -> Notice {
    let what = if own == NoteKind::Text { "Texte" } else { "Note" };
    plain(format!("{what} : cliquez où écrire. Échap pour renoncer."))
}

/// Sous la note que l'on écrit, près de la limite : le compte, puis ce qui se passe. Vrai si elle est pleine.
pub fn room(signs: usize) -> Option<(String, bool)> {
    if signs >= MAX_NOTE {
        return Some((format!("{} signes : la note est pleine.", count(MAX_NOTE)), true));
    }
    (signs + LOW >= MAX_NOTE).then(|| (format!("{} sur {}", count(signs), count(MAX_NOTE)), false))
}

/// Un collage trop long. `signs` : ce qu'aurait eu la note.
pub fn too_long(signs: usize) -> Notice {
    plain(format!(
        "Ce texte a {} signes, une note en garde {}. Rien n'est collé.",
        count(signs),
        count(MAX_NOTE)
    ))
}

/// Sa première ligne écrite, courte : ce qui la nomme dans un titre ou une liste.
pub fn title(note: &Note) -> String {
    let text = many_lines(&note.text);
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    line.map_or_else(|| EMPTY.to_owned(), |line| short(line, TITLE))
}

/// La première ligne qui contient ce texte cherché, courte. `wanted` est déjà sans casse ni accents.
pub(crate) fn line_with(note: &Note, wanted: &str) -> Option<String> {
    let mut lines = note.text.lines();
    let line = lines.find(|line| kyf_model::fold(line).contains(wanted))?;
    Some(short(&kyf_model::one_line(line), TITLE))
}

fn short(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// Une note, telle que la dit le lecteur d'écran : « Note : attention, Lien de secours, choisie ».
pub(crate) fn spoken(note: &Note, chosen: bool) -> String {
    // Un lecteur d'écran demande à chaque image le nom de tout ce qui se voit : seul le début d'un long texte se nettoie.
    let start = note.text.char_indices().nth(2 * SPOKEN);
    let start = start.and_then(|(end, _)| note.text.get(..end));
    let text = start
        .map(many_lines)
        .filter(|text| text.chars().count() > SPOKEN)
        .unwrap_or_else(|| many_lines(&note.text));
    let text = if text.is_empty() {
        "vide".to_owned()
    } else {
        short(&text, SPOKEN)
    };
    let own = kind_of(note.kind);
    let chosen = match (chosen, note.kind) {
        (false, _) => "",
        (true, NoteKind::Text) => ", choisi",
        (true, _) => ", choisie",
    };
    format!("{own}, {text}{chosen}")
}

pub(crate) fn refusal(refusal: &Refusal) -> Option<String> {
    match refusal {
        Refusal::NoteTooLong { count: signs } => Some(format!(
            "Ce texte a {} signes, une note en garde {}. Rien n'a changé.",
            count(*signs),
            count(MAX_NOTE)
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{ObjectId, Position};

    #[test]
    fn les_phrases_de_la_planche() {
        assert_eq!(
            armed(NoteKind::Text).to_string(),
            "Texte : cliquez où écrire. Échap pour renoncer."
        );
        assert_eq!(
            armed(NoteKind::Routing).to_string(),
            "Note : cliquez où écrire. Échap pour renoncer."
        );
        assert_eq!(room(3_799), None);
        assert_eq!(
            room(3_950),
            Some(("3\u{202f}950 sur 4\u{202f}000".to_owned(), false))
        );
        assert_eq!(
            room(4_000),
            Some(("4\u{202f}000 signes : la note est pleine.".to_owned(), true))
        );
        assert_eq!(
            too_long(5_200).to_string(),
            "Ce texte a 5\u{202f}200 signes, une note en garde 4\u{202f}000. Rien n'est collé."
        );
        assert_eq!(kind_of(NoteKind::Warning), "Note : attention");
        assert_eq!(kind_of(NoteKind::Text), "Texte");
    }

    #[test]
    fn une_note_se_nomme_par_sa_premiere_ligne() {
        let note = |text: &str| {
            Note::new(
                ObjectId::new("n"),
                NoteKind::Info,
                text,
                Position { x: 0.0, y: 0.0 },
            )
        };
        assert_eq!(title(&note("\n  Badge requis \nle soir")), "Badge requis");
        assert_eq!(title(&note(" ")), "Note vide");
        assert_eq!(title(&note(&"é".repeat(60))).chars().count(), 41);
        assert_eq!(spoken(&note("Badge"), true), "Note : info, Badge, choisie");
    }
}
