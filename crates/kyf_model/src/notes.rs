//! Les notes : un texte, une forme, une flèche ou une image posés sur le plan.

use crate::{
    Color, Counted, Document, Extent, Listed, ModelError, ObjectId, Position, has_valid_group, is_within,
    size,
};
use std::fmt;

/// Caractères du texte d'une note, au plus.
pub const MAX_NOTE: usize = 4_000;
/// Largeur d'une note qui ne dit pas la sienne.
pub const NOTE_WIDTH: f64 = 250.0;
/// Plus grand angle d'une note, en valeur absolue, en degrés.
pub const MAX_ANGLE: f64 = 360.0;

/// Ce qu'est une note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// Un texte, sans fond.
    #[default]
    Text,
    /// Une note, sur un fond.
    Note,
    /// Une note d'information.
    Info,
    /// Une mise en garde.
    Warning,
    /// Des routes, en chasse fixe.
    Routing,
    /// Un rectangle.
    Rectangle,
    /// Une ellipse.
    Ellipse,
    /// Un nuage.
    Cloud,
    /// Un cylindre.
    Cylinder,
    /// Une flèche, de [`Note::position`] à [`Note::tip`].
    Arrow,
    /// Une image.
    Image,
}

/// La sorte d'une image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ImageKind {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
}

/// Le nom d'une image du fichier : l'empreinte SHA-256 de son contenu et sa sorte. Deux fois la même image n'en font qu'une, et le nom du
/// fichier d'où elle vient n'y est pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageName {
    /// L'empreinte de son contenu.
    pub hash: [u8; 32],
    /// Sa sorte.
    pub kind: ImageKind,
}

impl ImageName {
    /// Le nom que dit ce texte : `images/`, 64 chiffres hexadécimaux en minuscules, puis `.png` ou `.jpg`. `None` pour tout autre texte.
    pub fn parse(text: &str) -> Option<Self> {
        let digit = |byte: u8| match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        };
        let (digits, kind) = text.strip_prefix("images/")?.split_once('.')?;
        let kind = match kind {
            "png" => ImageKind::Png,
            "jpg" => ImageKind::Jpeg,
            _ => return None,
        };
        let mut hash = [0; 32];
        if digits.len() != 2 * hash.len() {
            return None;
        }
        let (pairs, _) = digits.as_bytes().as_chunks::<2>();
        for (byte, &[high, low]) in hash.iter_mut().zip(pairs) {
            *byte = digit(high)? << 4 | digit(low)?;
        }
        Some(Self { hash, kind })
    }
}

impl fmt::Display for ImageName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("images/")?;
        for byte in self.hash {
            write!(f, "{byte:02x}")?;
        }
        f.write_str(match self.kind {
            ImageKind::Png => ".png",
            ImageKind::Jpeg => ".jpg",
        })
    }
}

/// Une note.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Sa page ; `None` : la première. Une page qui n'est pas dans le document est refusée.
    pub page: Option<ObjectId>,
    /// Ce qu'elle est.
    pub kind: NoteKind,
    /// Son texte, [`MAX_NOTE`] caractères au plus, sur plusieurs lignes s'il le faut.
    pub text: String,
    /// Son coin en haut à gauche ; le départ d'une flèche. La hauteur d'un texte suit ce qu'il dit : son centre bougerait à la frappe.
    pub position: Position,
    /// Sa largeur et sa hauteur ; sinon celles de sa sorte. La hauteur d'un texte n'est qu'une indication.
    pub size: Option<Extent>,
    /// La pointe d'une flèche.
    pub tip: Option<Position>,
    /// Son angle, en degrés, dans le sens des aiguilles d'une montre, autour de son centre.
    pub angle: f64,
    /// Sa couleur ; sinon celle de sa sorte.
    pub color: Option<Color>,
    /// Son image. Elle peut manquer au fichier.
    pub image: Option<ImageName>,
    /// Ce qui porte le même groupe se choisit ensemble.
    pub group: Option<ObjectId>,
}

impl Note {
    /// Une note droite, sur la première page.
    pub fn new(id: ObjectId, kind: NoteKind, text: impl Into<String>, position: Position) -> Self {
        Self {
            id,
            page: None,
            kind,
            text: text.into(),
            position,
            size: None,
            tip: None,
            angle: 0.0,
            color: None,
            image: None,
            group: None,
        }
    }
}

impl Document {
    /// Le même document, avec ces notes.
    ///
    /// # Errors
    /// Trop de notes, un identifiant en double, une page absente, une place hors du plan, un texte trop long, des côtés ou un angle hors
    /// de leurs bornes ; ou un document trop gros.
    pub fn with_notes(mut self, notes: Vec<Note>) -> Result<Self, ModelError> {
        Counted::Notes.allows(notes.len())?;
        self.has_new_ids(notes.iter().map(|note| &note.id), Listed::Notes)?;
        for note in &notes {
            self.has_page(&note.id, note.page.as_ref())?;
            if !note.position.is_valid() || note.tip.is_some_and(|tip| !tip.is_valid()) {
                return Err(ModelError::InvalidPosition(note.id.clone()));
            }
            let is_fine = note.size.is_none_or(Extent::is_valid)
                && note.angle.abs() <= MAX_ANGLE
                && is_within(&note.text, MAX_NOTE);
            if !is_fine {
                return Err(ModelError::InvalidNote(note.id.clone()));
            }
            has_valid_group(&note.id, note.group.as_ref())?;
        }
        let unsaid = self.unsaid();
        self.sizes.notes = size::lines("notes", &notes, |note| {
            size::note(note) + if note.page.is_none() { unsaid } else { 0 }
        });
        self.notes = notes;
        self.within_size()
    }

    /// Les notes, dans l'ordre du document : la dernière est dessinée au-dessus des autres.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MAX_COORDINATE, MAX_OBJECTS};

    fn note(id: &str) -> Note {
        Note::new(
            ObjectId::new(id),
            NoteKind::Info,
            "Deux\nlignes",
            Position::default(),
        )
    }

    #[test]
    fn une_note_hors_des_bornes_est_refusee() {
        let with = |spoil: fn(&mut Note)| {
            let mut own = note("n");
            spoil(&mut own);
            let refused = Document::default().with_notes(vec![note("m"), own]);
            refused.map_or_else(|error| error.code(), |_| "")
        };
        let far = Position {
            x: 0.0,
            y: -MAX_COORDINATE - 1.0,
        };
        assert!(Document::default().with_notes(vec![note("n")]).is_ok());
        assert_eq!(with(|own| own.text = "é".repeat(MAX_NOTE)), "");
        assert_eq!(with(|own| own.text = "é".repeat(MAX_NOTE + 1)), "MDL-019");
        assert_eq!(with(|own| own.id = ObjectId::new("m")), "MDL-001");
        assert_eq!(with(|own| own.page = Some(ObjectId::new("p"))), "MDL-015");
        assert_eq!(with(|own| own.tip = Some(Position::default())), "");
        let mut own = note("n");
        own.tip = Some(far);
        let refused = Document::default().with_notes(vec![own]);
        assert_eq!(refused.unwrap_err().code(), "MDL-003");
        assert_eq!(with(|own| own.position.x = f64::NAN), "MDL-003");
        assert_eq!(with(|own| own.angle = -MAX_ANGLE), "");
        assert_eq!(with(|own| own.angle = MAX_ANGLE + 1.0), "MDL-019");
        assert_eq!(with(|own| own.angle = f64::NAN), "MDL-019");
        let flat = |own: &mut Note| {
            own.size = Some(Extent {
                width: 10.0,
                height: 0.0,
            });
        };
        assert_eq!(with(flat), "MDL-019");
        assert_eq!(with(|own| own.group = Some(ObjectId::new("\u{1}"))), "MDL-021");
    }

    #[test]
    fn les_notes_ont_leur_nombre() {
        let many = |count: usize| {
            let notes = (0..count).map(|rank| note(&format!("n{rank}"))).collect();
            Document::default().with_notes(notes)
        };
        assert!(many(MAX_OBJECTS).is_ok());
        let refused = many(MAX_OBJECTS + 1).unwrap_err();
        assert_eq!(refused, ModelError::TooMany(Counted::Notes));
    }

    #[test]
    fn le_nom_d_une_image_ne_s_ecrit_que_d_une_facon() {
        let digits = "00ff".repeat(16);
        for end in ["png", "jpg"] {
            let text = format!("images/{digits}.{end}");
            assert_eq!(ImageName::parse(&text).unwrap().to_string(), text);
        }
        let upper = digits.to_uppercase();
        for wrong in [
            String::new(),
            format!("{digits}.png"),
            format!("images/{digits}"),
            format!("images/{digits}.PNG"),
            format!("images/{digits}.jpeg"),
            format!("images/{digits}.png.png"),
            format!("images/{upper}.png"),
            format!("images/../{}.png", "0".repeat(61)),
            format!("images/{}.png", "é".repeat(32)),
            format!("images/{}.png", &digits[1..]),
            format!("images/{digits}0.png"),
        ] {
            assert_eq!(ImageName::parse(&wrong), None, "{wrong}");
        }
    }
}
