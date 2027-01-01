//! Les objets d'un PDF, leur table, et la façon d'y écrire un nombre ou un texte.

use crate::RenderError;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::fmt::{self, Write as _};
use std::io::Write as _;

/// Ce que l'on compresse entre deux demandes d'arrêt.
const CHUNK: usize = 1 << 18;

/// Un fichier en cours. Un objet se désigne par son numéro, à partir de 1.
pub struct File<'a> {
    /// Vrai si l'on y renonce.
    stops: &'a dyn Fn() -> bool,
    objects: Vec<Vec<u8>>,
}

impl<'a> File<'a> {
    pub fn new(stops: &'a dyn Fn() -> bool) -> Self {
        Self {
            stops,
            objects: Vec::new(),
        }
    }

    /// Arrête tout si l'on y a renoncé.
    pub fn going(&self) -> Result<(), RenderError> {
        if (self.stops)() {
            return Err(RenderError::Stopped);
        }
        Ok(())
    }

    /// Un numéro, pour un objet que l'on écrira plus tard.
    pub fn reserve(&mut self) -> usize {
        self.add(String::new())
    }

    /// Ajoute un objet.
    pub fn add(&mut self, content: String) -> usize {
        self.objects.push(content.into_bytes());
        self.objects.len()
    }

    /// Écrit un objet réservé.
    pub fn set(&mut self, number: usize, content: String) {
        if let Some(own) = number.checked_sub(1).and_then(|rank| self.objects.get_mut(rank)) {
            *own = content.into_bytes();
        }
    }

    /// Ajoute des octets compressés. `more` : ce que leur en-tête dit de plus.
    pub fn stream(&mut self, more: &str, bytes: &[u8]) -> Result<usize, RenderError> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        for part in bytes.chunks(CHUNK) {
            self.going()?;
            // Écrire dans un vecteur n'échoue jamais.
            let _ = encoder.write_all(part);
        }
        let packed = encoder.finish().unwrap_or_default();
        let head = format!("<<{more}/Filter/FlateDecode/Length {}>>stream\n", packed.len());
        let mut object = head.into_bytes();
        object.extend(packed);
        object.extend(b"\nendstream");
        self.objects.push(object);
        Ok(self.objects.len())
    }

    /// Le fichier entier. `root` : son catalogue ; `info` : ce qu'il dit de lui-même.
    pub fn finish(self, root: usize, info: Option<usize>) -> Vec<u8> {
        let size: usize = self.objects.iter().map(|own| own.len() + 48).sum();
        let mut out = Vec::with_capacity(size + 256);
        // Quatre octets au-delà de 127 : un programme qui transporte le fichier n'y voit pas du texte.
        out.extend(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n");
        let mut table = String::from("0000000000 65535 f \n");
        for (rank, object) in self.objects.iter().enumerate() {
            let _ = writeln!(table, "{:010} 00000 n ", out.len());
            out.extend(format!("{} 0 obj\n", rank + 1).bytes());
            out.extend(object);
            out.extend(b"\nendobj\n");
        }
        let count = self.objects.len() + 1;
        let start = out.len();
        let info = info.map(|info| format!("/Info {info} 0 R")).unwrap_or_default();
        out.extend(
            format!(
                "xref\n0 {count}\n{table}trailer\n<</Size {count}/Root {root} 0 R{info}>>\nstartxref\n{start}\n%%EOF\n"
            )
            .bytes(),
        );
        out
    }
}

/// Un nombre au millième de point, sans exposant : un PDF n'en lit pas.
#[derive(Clone, Copy)]
pub struct Number(pub f64);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        written(f, self.0, 1_000.0)
    }
}

/// Un nombre au millionième, pour une échelle.
#[derive(Clone, Copy)]
pub struct Fine(pub f64);

impl fmt::Display for Fine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        written(f, self.0, 1_000_000.0)
    }
}

fn written(f: &mut fmt::Formatter<'_>, value: f64, part: f64) -> fmt::Result {
    let value = (value * part).round() / part;
    // « -0 » et « 0 » sont le même nombre, et ce qui n'en est pas un n'a pas de place.
    let value = if value == 0.0 || !value.is_finite() {
        0.0
    } else {
        value
    };
    write!(f, "{value}")
}

/// Un texte en UTF-16, chaque octet par deux chiffres. `is_marked` : avec la marque qui le dit, pour un texte hors d'une police.
pub fn utf16(text: &str, is_marked: bool) -> String {
    let mark = is_marked.then_some(0xfeff);
    let mut out = String::new();
    for unit in mark.into_iter().chain(text.encode_utf16()) {
        let _ = write!(out, "{unit:04X}");
    }
    out
}
