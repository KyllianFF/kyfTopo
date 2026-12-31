//! De quoi faire un fichier `.vsdx` dans les essais : une archive sans compression.

/// Range ces parties dans une archive.
pub fn pack(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, bytes) in parts {
        let start = out.len() as u32;
        let mut common = Vec::new();
        for half in [20_u16, 0, 0, 0, 0] {
            common.extend(half.to_le_bytes());
        }
        for word in [crc(bytes), bytes.len() as u32, bytes.len() as u32] {
            common.extend(word.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0; 2]);
        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(*bytes);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&common);
        list.extend([0; 10]);
        list.extend(start.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (start, count) = (out.len() as u32, (parts.len() as u16).to_le_bytes());
    let size = list.len() as u32;
    out.extend(list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count);
    out.extend(count);
    out.extend(size.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    out
}

/// La somme de contrôle des archives.
fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

macro_rules! parts {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("siege/", $name)) as &[u8])),*]
    };
}

/// Le dessin de `siege/`, partie par partie.
pub const SIEGE: [(&str, &[u8]); 15] = parts![
    "[Content_Types].xml",
    "_rels/.rels",
    "visio/document.xml",
    "visio/_rels/document.xml.rels",
    "visio/masters/masters.xml",
    "visio/masters/_rels/masters.xml.rels",
    "visio/masters/master1.xml",
    "visio/masters/master2.xml",
    "visio/masters/master3.xml",
    "visio/masters/master4.xml",
    "visio/masters/master5.xml",
    "visio/pages/pages.xml",
    "visio/pages/_rels/pages.xml.rels",
    "visio/pages/page1.xml",
    "visio/pages/page2.xml",
];
