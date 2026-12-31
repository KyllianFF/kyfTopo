//! Une archive ZIP, sans date ni auteur : le même plan donne toujours le même fichier.

use flate2::Compression;
use flate2::write::DeflateEncoder;
use std::io::Write as _;

/// Le 1er janvier 1980, la plus ancienne date d'une archive : la vraie n'a rien à y faire.
const DATE: u16 = 0x21;
/// Compressé, sans autre réglage.
const DEFLATED: u16 = 8;

/// Une archive de ces fichiers, dans cet ordre. `None` si elle passe quatre gigaoctets, ce que ses titres ne savent pas dire.
pub fn pack(files: &[(String, String)]) -> Option<Vec<u8>> {
    let (mut bytes, mut list) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let mut packer = DeflateEncoder::new(Vec::new(), Compression::default());
        packer.write_all(text.as_bytes()).ok()?;
        let data = packer.finish().ok()?;
        let start = u32::try_from(bytes.len()).ok()?;
        let mut common = Vec::new();
        // Version 2.0, aucune marque.
        for value in [20, 0, DEFLATED, 0, DATE] {
            common.extend(u16::to_le_bytes(value));
        }
        for value in [
            crc32fast::hash(text.as_bytes()),
            u32::try_from(data.len()).ok()?,
            u32::try_from(text.len()).ok()?,
        ] {
            common.extend(value.to_le_bytes());
        }
        common.extend(u16::try_from(name.len()).ok()?.to_le_bytes());
        common.extend([0; 2]);
        bytes.extend(b"PK\x03\x04");
        bytes.extend(&common);
        bytes.extend(name.as_bytes());
        bytes.extend(data);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(common);
        list.extend([0; 10]);
        list.extend(start.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let count = u16::try_from(files.len()).ok()?.to_le_bytes();
    let (size, start) = (u32::try_from(list.len()).ok()?, u32::try_from(bytes.len()).ok()?);
    bytes.extend(list);
    bytes.extend(b"PK\x05\x06\0\0\0\0");
    bytes.extend([count, count].concat());
    bytes.extend(size.to_le_bytes());
    bytes.extend(start.to_le_bytes());
    bytes.extend([0; 2]);
    Some(bytes)
}
