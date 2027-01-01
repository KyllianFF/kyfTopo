//! Le format `.kyftopo`, vu du dehors : ce qui s'écrit se relit, ce qui est inconnu demeure, ce qui est abîmé est refusé.
#![cfg(test)]

mod archive;
mod details;
mod limits;
mod pages;
mod random;
mod round;
mod unknown;
mod witness;
mod zones;

use flate2::Compression;
use flate2::write::DeflateEncoder;
use kyf_format::{FormatError, Kept, Opened, Routes};
use kyf_model::Document;
use std::io::{Read, Write};

const MIMETYPE: &[u8] = b"application/x-kyftopo";
const MANIFEST: &str = r#"{"format":1,"requires":[],"writer":"0"}"#;

/// Une entrée d'une archive faite à la main.
#[derive(Clone)]
struct Part {
    name: Vec<u8>,
    method: u16,
    flags: u16,
    data: Vec<u8>,
    crc: u32,
    size: u32,
}

impl Part {
    fn stored(name: &str, content: &[u8]) -> Self {
        Self {
            name: name.as_bytes().to_vec(),
            method: 0,
            flags: 0,
            data: content.to_vec(),
            crc: crc32fast::hash(content),
            size: content.len() as u32,
        }
    }

    fn deflated(name: &str, content: &[u8]) -> Self {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(content).unwrap();
        Self {
            method: 8,
            data: encoder.finish().unwrap(),
            ..Self::stored(name, content)
        }
    }

    /// Les 26 octets communs à ses deux titres.
    fn common(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for value in [20, self.flags, self.method, 0x1234, 0x5678] {
            bytes.extend(value.to_le_bytes());
        }
        for value in [self.crc, self.data.len() as u32, self.size] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend((self.name.len() as u16).to_le_bytes());
        bytes.extend([0; 2]);
        bytes
    }

    fn local(&self) -> Vec<u8> {
        [&b"PK\x03\x04"[..], &self.common(), &self.name, &self.data].concat()
    }

    fn central(&self, offset: usize) -> Vec<u8> {
        let offset = (offset as u32).to_le_bytes();
        [
            &b"PK\x01\x02\x14\x00"[..],
            &self.common(),
            &[0; 10],
            &offset,
            &self.name,
        ]
        .concat()
    }
}

fn end(count: usize, size: usize, start: usize) -> Vec<u8> {
    let count = (count as u16).to_le_bytes();
    let (size, start) = ((size as u32).to_le_bytes(), (start as u32).to_le_bytes());
    [&b"PK\x05\x06\0\0\0\0"[..], &count, &count, &size, &start, &[0; 2]].concat()
}

/// Une archive de ces entrées.
fn pack(parts: &[Part]) -> Vec<u8> {
    let (mut bytes, mut directory) = (Vec::new(), Vec::new());
    for part in parts {
        directory.extend(part.central(bytes.len()));
        bytes.extend(part.local());
    }
    let end = end(parts.len(), directory.len(), bytes.len());
    [bytes, directory, end].concat()
}

/// Un fichier avec ce manifeste, ce document et ces entrées en plus.
fn file(manifest: &str, document: &str, more: &[Part]) -> Vec<u8> {
    let mut parts = vec![
        Part::stored("mimetype", MIMETYPE),
        Part::stored("manifest.json", manifest.as_bytes()),
        Part::deflated("document.json", document.as_bytes()),
    ];
    parts.extend_from_slice(more);
    pack(&parts)
}

fn open_text(document: &str) -> Result<Opened, FormatError> {
    kyf_format::read(&file(MANIFEST, document, &[]))
}

fn code(result: Result<Opened, FormatError>) -> &'static str {
    match result {
        Ok(_) => "",
        Err(error) => {
            let text = error.to_string();
            assert!(text.starts_with(error.code()) && text.len() < 600, "{text}");
            error.code()
        }
    }
}

fn save(document: &Document, kept: &Kept, routes: &Routes) -> Vec<u8> {
    kyf_format::write(document, kept, routes, None).unwrap()
}

fn rewrite(opened: &Opened) -> Vec<u8> {
    save(&opened.document, &opened.kept, &opened.routes)
}

/// Ce que rend un fichier réécrit : dès deux pages, chaque objet y dit la sienne.
fn said(opened: &Opened) -> Opened {
    Opened {
        document: opened.document.explicit().into_owned(),
        ..opened.clone()
    }
}

/// Le contenu d'une entrée d'un fichier que nous avons écrit, lu sans passer par notre lecteur.
fn entry(bytes: &[u8], name: &str) -> Vec<u8> {
    let short = |at: usize| usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let long = |at: usize| short(at) + (short(at + 2) << 16);
    let mut at = 0;
    while bytes[at..].starts_with(b"PK\x03\x04") {
        let (packed, name_len) = (long(at + 18), short(at + 26));
        let own = &bytes[at + 30..at + 30 + name_len];
        let data = &bytes[at + 30 + name_len..][..packed];
        if own == name.as_bytes() {
            if short(at + 8) == 0 {
                return data.to_vec();
            }
            let mut content = Vec::new();
            flate2::read::DeflateDecoder::new(data)
                .read_to_end(&mut content)
                .unwrap();
            return content;
        }
        at += 30 + name_len + packed;
    }
    panic!("{name} absent")
}

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8(entry(bytes, "document.json")).unwrap()
}
