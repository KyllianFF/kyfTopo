//! Ce que l'installateur contient : kyfTopo, son désinstallateur et les avis de licence, compressés. `cargo xtask paquet` les prépare, et
//! `build.rs` les joint. Rien ne s'écrit nulle part avant d'être à sa place.

use kyf_install::{Item, Package, Version};
use kyf_storage::Fingerprint;
use std::io::Read;

/// Un fichier compressé, et de quoi reconnaître ce qu'il était.
struct Sealed {
    name: &'static str,
    /// Le SHA-256 du fichier décompressé.
    print: &'static str,
    /// Sa taille.
    size: usize,
    bytes: &'static [u8],
}

static PARCEL: Option<[Sealed; 3]> = include!(concat!(env!("OUT_DIR"), "/paquet.rs"));

/// La version de ce programme, donc celle de ce qu'il contient.
pub fn version() -> Version {
    // Cargo n'accepte pas autre chose que trois nombres ici ; un essai le vérifie.
    env!("CARGO_PKG_VERSION").parse().unwrap_or(Version(0, 0, 0))
}

/// Vrai si ce programme contient kyfTopo. Faux pour celui que l'on compile sans `cargo xtask paquet`.
pub fn is_here() -> bool {
    PARCEL.is_some()
}

/// Le contenu, décompressé en mémoire.
pub struct Contents {
    uninstaller: Vec<u8>,
    notices: Vec<u8>,
    program: Vec<u8>,
}

impl Contents {
    /// Décompresse tout, et compare chaque empreinte. `None` : ce programme ne contient rien, ou il est abîmé.
    pub fn open() -> Option<Self> {
        Self::from(PARCEL.as_ref()?)
    }

    fn from(parcel: &[Sealed; 3]) -> Option<Self> {
        let find = |item: Item| parcel.iter().find(|sealed| sealed.name == item.name())?.open();
        Some(Self {
            uninstaller: find(Item::Uninstaller)?,
            notices: find(Item::Notices)?,
            program: find(Item::Program)?,
        })
    }

    /// Ce que le moteur installe.
    pub fn package(&self) -> Package<'_> {
        Package {
            version: version(),
            uninstaller: &self.uninstaller,
            notices: &self.notices,
            program: &self.program,
        }
    }
}

impl Sealed {
    fn open(&self) -> Option<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.size);
        // Un octet de plus que prévu suffit à le refuser.
        let most = self.size as u64 + 1;
        flate2::read::DeflateDecoder::new(self.bytes)
            .take(most)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() == self.size && Fingerprint::of(&bytes).to_string() == self.print).then_some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn sealed(item: Item, content: &[u8]) -> Sealed {
        let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        packed.write_all(content).unwrap();
        Sealed {
            name: item.name(),
            print: Fingerprint::of(content).to_string().leak(),
            size: content.len(),
            bytes: packed.finish().unwrap().leak(),
        }
    }

    fn parcel() -> [Sealed; 3] {
        [
            sealed(Item::Program, b"le programme"),
            sealed(Item::Uninstaller, b"le retrait"),
            sealed(Item::Notices, b"les avis"),
        ]
    }

    #[test]
    fn le_paquet_rend_chaque_fichier() {
        let contents = Contents::from(&parcel()).unwrap();
        let package = contents.package();
        assert_eq!(package.program, b"le programme");
        assert_eq!(package.uninstaller, b"le retrait");
        assert_eq!(package.notices, b"les avis");
        assert_eq!(package.version.to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn un_paquet_abime_ne_s_ouvre_pas() {
        for spoil in [
            |sealed: &mut Sealed| sealed.size += 1,
            |sealed: &mut Sealed| sealed.size -= 1,
            |sealed: &mut Sealed| sealed.print = "00",
            |sealed: &mut Sealed| sealed.bytes = &sealed.bytes[..3],
            |sealed: &mut Sealed| sealed.name = "autre.exe",
        ] {
            let mut parcel = parcel();
            spoil(&mut parcel[0]);
            assert!(Contents::from(&parcel).is_none());
        }
    }
}
