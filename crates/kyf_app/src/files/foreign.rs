//! Reconnaître un schéma d'un autre programme, pour le nommer au lieu de dire « ce n'est pas un schéma ».

use kyf_exchange::visio::{ARCHIVE, OLD};

/// Un schéma d'un autre programme. L'import lit ceux de kyfRev, de draw.io et de Visio, et dit que faire d'un fichier protégé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foreign {
    /// De kyfRev.
    KyfRev,
    /// De draw.io.
    DrawIo,
    /// De Visio.
    Visio,
    /// Protégé par Office, qui en a chiffré le contenu : peut-être un dessin de Visio.
    Locked,
}

/// Où chercher la marque de draw.io : un en-tête XML et un commentaire peuvent la précéder.
const HEAD: usize = 4096;

impl Foreign {
    /// Ce que contiennent ces octets. Le nom du fichier ne compte pas : il peut mentir.
    pub(crate) fn of(bytes: &[u8]) -> Option<Self> {
        let holds = |bytes: &[u8], mark: &[u8]| bytes.windows(mark.len()).any(|part| part == mark);
        let text = Self::text(bytes);
        if Self::is_json(bytes) {
            // Même abîmé ou trop récent : l'import dira pourquoi il ne se lit pas.
            let is_known = holds(bytes, b"\"equipements\"")
                && (holds(bytes, b"\"format\"") || holds(bytes, b"\"version\""));
            return is_known.then_some(Self::KyfRev);
        }
        if text.starts_with(b"<") {
            let head = &text[..text.len().min(HEAD)];
            if holds(head, b"<VisioDocument") {
                return Some(Self::Visio);
            }
            let is_drawing = holds(head, b"<mxfile") || holds(head, b"<mxGraphModel");
            return is_drawing.then_some(Self::DrawIo);
        }
        if bytes.starts_with(&OLD) {
            // Un ancien fichier d'Office, ou le dehors d'un fichier protégé : le nom de ses parties le dit.
            let has_part = |name: &str| {
                let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
                holds(bytes, &name)
            };
            return if has_part("EncryptedPackage") {
                Some(Self::Locked)
            } else {
                has_part("VisioDocument").then_some(Self::Visio)
            };
        }
        let is_visio = Self::is_archive(bytes) && holds(bytes, b"visio/document.xml");
        is_visio.then_some(Self::Visio)
    }

    /// Sans ce qui peut précéder un texte.
    fn text(bytes: &[u8]) -> &[u8] {
        let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        text.trim_ascii_start()
    }

    /// Vrai pour un objet JSON, comme un schéma de kyfRev.
    pub(crate) fn is_json(bytes: &[u8]) -> bool {
        Self::text(bytes).starts_with(b"{")
    }

    /// Vrai pour une archive, comme un dessin Visio, même abîmée au point de ne plus dire ce qu'elle contient.
    pub(crate) fn is_archive(bytes: &[u8]) -> bool {
        bytes.starts_with(&ARCHIVE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_programme_est_reconnu_a_son_contenu() {
        let siege = include_bytes!("../../../../assets/samples/siege.json");
        assert_eq!(Foreign::of(siege), Some(Foreign::KyfRev));
        let recent = br#"{"format":9,"equipements":[]}"#;
        assert_eq!(Foreign::of(recent), Some(Foreign::KyfRev));
        // Coupé en route.
        assert_eq!(Foreign::of(&siege[..siege.len() / 2]), Some(Foreign::KyfRev));
        for drawing in [
            &b"<mxfile host=\"app\"><diagram/></mxfile>"[..],
            b"\xef\xbb\xbf<?xml version=\"1.0\"?>\n<mxGraphModel/>",
        ] {
            assert_eq!(Foreign::of(drawing), Some(Foreign::DrawIo));
        }
        assert_eq!(
            Foreign::of(b"PK\x03\x04......visio/document.xml...."),
            Some(Foreign::Visio)
        );
        let older = br#"<?xml version="1.0"?><VisioDocument/>"#;
        assert_eq!(Foreign::of(older), Some(Foreign::Visio));
        let mut old = OLD.to_vec();
        old.extend("VisioDocument".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(Foreign::of(&old), Some(Foreign::Visio));
    }

    /// Office chiffre le contenu d'un fichier protégé : rien ne dit de quel programme il vient.
    #[test]
    fn un_fichier_protege_est_reconnu() {
        let mut bytes = OLD.to_vec();
        for word in ["EncryptedPackage", "VisioDocument"] {
            bytes.extend(word.encode_utf16().flat_map(u16::to_le_bytes));
            assert_eq!(Foreign::of(&bytes), Some(Foreign::Locked));
        }
    }

    #[test]
    fn le_reste_n_est_a_personne() {
        for bytes in [
            &b""[..],
            b"{",
            br#"{"format":2}"#,
            br#"{"nom":"un reglage"}"#,
            b"<html><body/></html>",
            b"PK\x03\x04word/document.xml",
            &OLD,
            b"du texte",
        ] {
            assert_eq!(Foreign::of(bytes), None);
        }
    }
}
