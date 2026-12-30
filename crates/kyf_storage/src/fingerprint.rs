//! L'empreinte d'un contenu.

use sha2::{Digest, Sha256};
use std::fmt;

/// Le SHA-256 d'un contenu : deux contenus différents n'ont pas la même. Une date ou une taille ne suffirait pas.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    /// L'empreinte de ces octets.
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// Ses seize premiers chiffres, pour un nom de fichier.
    pub(crate) fn short(&self) -> String {
        let mut text = self.to_string();
        text.truncate(16);
        text
    }
}

/// En hexadécimal, comme tous les outils l'écrivent.
impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'exemple « abc » de la norme (FIPS 180-4).
    #[test]
    fn l_empreinte_est_celle_de_la_norme() {
        let found = Fingerprint::of(b"abc");
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(found.to_string(), expected);
        assert_eq!(found.short(), expected[..16]);
    }
}
