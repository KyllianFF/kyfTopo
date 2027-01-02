//! Les images du schéma : `images/`, l'empreinte de leur contenu, puis `.png` ou `.jpg`. Le document ne les connaît que par leur nom ;
//! leurs octets restent ici, à côté de l'inconnu, et partagent sa borne.
//!
//! Une image que plus aucune note ne cite demeure en mémoire, pour « Annuler », et ne s'écrit pas.

use crate::archive::Entry;
use crate::kept::Kept;
use crate::{MAX_KEPT_COUNT, MAX_KEPT_ENTRIES};
use kyf_model::{Document, ImageKind, ImageName};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt;

/// Octets d'une image, au plus.
pub const MAX_IMAGE: usize = 20 * 1024 * 1024;
/// Points d'une image, au plus : décompressée, elle prend quatre octets par point.
pub const MAX_PIXELS: u64 = 50_000_000;

/// Une image du fichier. Seul son en-tête a été lu : elle peut encore ne pas se décoder.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    /// Son contenu.
    pub bytes: Vec<u8>,
    /// Sa sorte.
    pub kind: ImageKind,
    /// Sa largeur, en points.
    pub width: u32,
    /// Sa hauteur, en points.
    pub height: u32,
}

impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Image({:?}, {} × {})", self.kind, self.width, self.height)
    }
}

/// Pourquoi une image ne rejoint pas le schéma.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoImage {
    /// Ni PNG, ni JPEG, ou un en-tête illisible.
    Unknown,
    /// Plus de [`MAX_IMAGE`] octets.
    TooLarge,
    /// Plus de [`MAX_PIXELS`] points.
    TooManyPixels,
    /// Les images et l'inconnu du fichier n'ont plus de place.
    Full,
    /// Le schéma est en lecture seule.
    ReadOnly,
}

/// La sorte d'une image, sa largeur et sa hauteur, lues dans son en-tête. `None` si ce n'est ni un PNG, ni un JPEG.
pub fn measure(bytes: &[u8]) -> Option<(ImageKind, u32, u32)> {
    let png = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR");
    let (kind, width, height) = match png {
        Some(rest) => {
            let long = |at: usize| Some(u32::from_be_bytes(rest.get(at..at + 4)?.try_into().ok()?));
            (ImageKind::Png, long(0)?, long(4)?)
        }
        None => {
            let (width, height) = jpeg(bytes)?;
            (ImageKind::Jpeg, width, height)
        }
    };
    (width > 0 && height > 0).then_some((kind, width, height))
}

/// La largeur et la hauteur d'un JPEG : ses morceaux se suivent, et l'un d'eux les dit.
fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut rest = bytes.strip_prefix(b"\xff\xd8")?;
    loop {
        let [0xff, marker, after @ ..] = rest else {
            return None;
        };
        match marker {
            // Du remplissage.
            0xff => rest = rest.get(1..)?,
            // Un signe sans contenu.
            0x01 | 0xd0..=0xd7 => rest = after,
            // Le dessin commence, ou finit, sans que sa taille soit dite.
            0xd8..=0xda => return None,
            _ => {
                let size = usize::from(u16::from_be_bytes([*after.first()?, *after.get(1)?]));
                let own = after.get(..size)?;
                if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                    let [_, _, _, high, low, wide, narrow, ..] = own else {
                        return None;
                    };
                    let side = |high: u8, low: u8| u32::from(u16::from_be_bytes([high, low]));
                    return Some((side(*wide, *narrow), side(*high, *low)));
                }
                // Une taille compte ses deux octets : sans eux, on n'avancerait pas.
                rest = after.get(size.max(2)..)?;
            }
        }
    }
}

fn is_small(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// Les images que les notes de ce document montrent.
pub(crate) fn cited(document: &Document) -> HashSet<ImageName> {
    document.notes().iter().filter_map(|note| note.image).collect()
}

impl Kept {
    /// Ajoute une image, et rend le nom qu'une note doit citer. Une image déjà là ne prend pas plus de place. Sans note qui la cite, elle ne
    /// s'écrit pas.
    ///
    /// # Errors
    /// Ce n'est pas une image que le fichier accepte, ou il n'y a plus de place.
    pub fn add_image(&mut self, bytes: &[u8]) -> Result<ImageName, NoImage> {
        if self.is_locked() {
            return Err(NoImage::ReadOnly);
        }
        if bytes.len() > MAX_IMAGE {
            return Err(NoImage::TooLarge);
        }
        let (kind, width, height) = measure(bytes).ok_or(NoImage::Unknown)?;
        if !is_small(width, height) {
            return Err(NoImage::TooManyPixels);
        }
        let name = ImageName {
            hash: Sha256::digest(bytes).into(),
            kind,
        };
        let text = name.to_string();
        // Le même nom, même avec d'autres majuscules, ne peut pas être deux fois dans une archive. La nôtre a le bon contenu.
        let is_other = |entry: &Entry| !entry.name.eq_ignore_ascii_case(&text);
        let images = self.images.iter().filter(|(own, _)| **own != name);
        let others = self.entries.iter().filter(|entry| is_other(entry));
        let (mut count, mut size) = (0, 0);
        for entry in others.chain(images.map(|(_, entry)| entry)) {
            count += 1;
            size += entry.size;
        }
        if count >= MAX_KEPT_COUNT || size + bytes.len() > MAX_KEPT_ENTRIES {
            return Err(NoImage::Full);
        }
        self.entries.retain(is_other);
        self.images.insert(name, Entry::stored(&text, bytes));
        Ok(name)
    }

    /// Une image, si le fichier l'a et si elle peut se montrer : dans ses bornes, et avec le contenu que son nom annonce.
    pub fn image(&self, name: &ImageName) -> Option<Image> {
        let bytes = self.images.get(name)?.content(MAX_IMAGE)?;
        let (kind, width, height) = measure(&bytes)?;
        let is_own = kind == name.kind && <[u8; 32]>::from(Sha256::digest(&bytes)) == name.hash;
        (is_own && is_small(width, height)).then_some(Image {
            bytes,
            kind,
            width,
            height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let (width, height) = (width.to_be_bytes(), height.to_be_bytes());
        [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &width, &height, b"suite"].concat()
    }

    fn jpg(before: &[u8]) -> Vec<u8> {
        [
            &b"\xff\xd8"[..],
            before,
            b"\xff\xc2\0\x0b\x08\x01\x02\x03\x04\x01\0\0\0",
        ]
        .concat()
    }

    #[test]
    fn la_taille_d_une_image_se_lit_dans_son_en_tete() {
        assert_eq!(measure(&png(640, 480)), Some((ImageKind::Png, 640, 480)));
        for before in [
            &b""[..],
            b"\xff\xe0\0\x04ab",
            b"\xff\xff\xff\xe1\0\x02\xff\x01\xff\xc4\0\x03h",
        ] {
            assert_eq!(measure(&jpg(before)), Some((ImageKind::Jpeg, 0x304, 0x102)));
        }
        let whole = png(1, 1);
        for wrong in [
            &b""[..],
            b"GIF89a",
            b"\xff\xd8",
            b"\xff\xd8\xff\xd9",
            b"\xff\xd8\xff\xda\0\x02\xff\xc0\0\x0b\x08\x01\x02\x03\x04\x01\0\0\0",
            b"\xff\xd8\xff\xe0\0\0",
            b"\xff\xd8\xff\xe0\xff\xff",
            b"\xff\xd8\xff\xc0\0\x04\x08\x01",
            b"\xff\xd8\0\0",
            &whole[..20],
            &png(0, 5),
        ] {
            assert_eq!(measure(wrong), None, "{wrong:?}");
        }
        // Coupée n'importe où, elle se refuse sans rien casser.
        for end in 0..whole.len() {
            measure(&whole[..end]);
            measure(&jpg(b"\xff\xe0\0\x04ab")[..end.min(20)]);
        }
    }

    #[test]
    fn une_image_refusee_dit_pourquoi() {
        let mut kept = Kept::default();
        assert_eq!(kept.add_image(b"<svg/>"), Err(NoImage::Unknown));
        assert_eq!(kept.add_image(&png(10_000, 5_001)), Err(NoImage::TooManyPixels));
        assert_eq!(kept.add_image(&vec![0; MAX_IMAGE + 1]), Err(NoImage::TooLarge));
        assert!(kept.is_empty());
        let heavy = |rank: u32| {
            let mut bytes = png(10_000, rank);
            bytes.resize(MAX_IMAGE, 0);
            bytes
        };
        let first = kept.add_image(&heavy(1)).unwrap();
        kept.add_image(&heavy(2)).unwrap();
        assert_eq!(kept.add_image(&heavy(3)), Err(NoImage::Full));
        // La même n'en fait qu'une.
        assert_eq!(kept.add_image(&heavy(1)), Ok(first));
        let image = kept.image(&first).unwrap();
        assert_eq!(
            (image.width, image.height, image.bytes.len()),
            (10_000, 1, MAX_IMAGE)
        );
        kept.is_locked = true;
        assert_eq!(kept.add_image(&png(1, 1)), Err(NoImage::ReadOnly));
    }
}
