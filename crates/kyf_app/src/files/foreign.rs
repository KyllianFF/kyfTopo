//! Reconnaître un schéma d'un autre programme, pour le nommer au lieu de dire « ce n'est pas un schéma ».

use kyf_exchange::kyfrev::{self, ImportError};

/// Un schéma d'un autre programme. Ceux de draw.io et de Visio s'importent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foreign {
    /// De kyfRev. kyfTopo n'en lit pas les zones, les notes ni les autres pages.
    KyfRev,
    /// De draw.io.
    DrawIo,
    /// De Visio.
    Visio,
}

/// Où chercher la marque de draw.io : un en-tête XML et un commentaire peuvent la précéder.
const HEAD: usize = 4096;
/// Le début d'un ancien fichier d'Office, et le nom de la partie qui en fait un dessin Visio.
const OLE: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";

impl Foreign {
    /// Ce que contiennent ces octets. Le nom du fichier ne compte pas : il peut mentir.
    pub(crate) fn of(bytes: &[u8]) -> Option<Self> {
        let holds = |bytes: &[u8], mark: &[u8]| bytes.windows(mark.len()).any(|part| part == mark);
        let text = bytes
            .strip_prefix(b"\xef\xbb\xbf")
            .unwrap_or(bytes)
            .trim_ascii_start();
        if text.starts_with(b"{") {
            let is_known = !matches!(
                kyfrev::read(bytes),
                Err(ImportError::Unreadable { .. } | ImportError::NotASchema | ImportError::TooLarge)
            );
            return (is_known && holds(bytes, b"\"equipements\"")).then_some(Self::KyfRev);
        }
        if text.starts_with(b"<") {
            let head = &text[..text.len().min(HEAD)];
            if holds(head, b"<VisioDocument") {
                return Some(Self::Visio);
            }
            let is_drawing = holds(head, b"<mxfile") || holds(head, b"<mxGraphModel");
            return is_drawing.then_some(Self::DrawIo);
        }
        let wide: Vec<u8> = "VisioDocument"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let is_visio = (bytes.starts_with(b"PK") && holds(bytes, b"visio/document.xml"))
            || (bytes.starts_with(OLE) && holds(bytes, &wide));
        is_visio.then_some(Self::Visio)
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
        let mut old = OLE.to_vec();
        old.extend("VisioDocument".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(Foreign::of(&old), Some(Foreign::Visio));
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
            OLE,
            b"du texte",
        ] {
            assert_eq!(Foreign::of(bytes), None);
        }
    }
}
