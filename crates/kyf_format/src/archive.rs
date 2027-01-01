//! L'archive ZIP : ce que kyfTopo écrit, et ce qu'en fait un outil courant qui la recompresse. Tout le reste est refusé.
//!
//! Rien n'est jamais extrait : un nom d'entrée n'est qu'une étiquette. Les tailles annoncées servent à refuser, jamais à
//! faire confiance : ce qui sort de la décompression est compté.

use crate::error::{Excess, FormatError, short};
use crate::{MAX_ENTRIES, MAX_FILE, MAX_UNPACKED, entry};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Decompress, FlushDecompress, Status};
use std::collections::HashSet;
use std::io::Write;
use std::sync::Arc;

/// Octets du nom d'une entrée, au plus.
const MAX_ENTRY_NAME: usize = 200;

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
/// L'annonce facultative des tailles, après les données.
const DESCRIPTOR: u32 = 0x0807_4b50;
const LOCAL_SIZE: usize = 30;
const CENTRAL_SIZE: usize = 46;
const END_SIZE: usize = 22;
/// Le 1er janvier 1980, la première date d'un ZIP : un fichier ne dit pas quand il a été écrit.
const DATE: u16 = 0x0021;

const STORED: u16 = 0;
const DEFLATED: u16 = 8;

const ENCRYPTED: u16 = 1 << 0;
/// Le degré de compression, sans effet à la lecture.
const LEVEL: u16 = 0b110;
/// Les tailles suivent les données.
const DESCRIBED: u16 = 1 << 3;
/// Le nom est en UTF-8.
const UTF8: u16 = 1 << 11;

/// Une entrée, encore compressée. La copier ne coûte presque rien.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: Arc<str>,
    method: u16,
    crc: u32,
    /// Sa taille, une fois décompressée.
    pub size: usize,
    data: Arc<[u8]>,
}

impl Entry {
    /// Son contenu, s'il tient en `most` octets.
    pub fn content(&self, most: usize) -> Option<Vec<u8>> {
        let found = Found {
            name: &self.name,
            method: self.method,
            crc: self.crc,
            size: self.size,
            data: &self.data,
            fault: None,
        };
        found.read("images", most).ok()
    }

    /// Mémoire estimée, en octets.
    pub fn weight(&self) -> usize {
        size_of::<Self>() + self.name.len() + self.data.len()
    }
}

/// Une archive ouverte.
pub struct Archive<'a> {
    /// Ses entrées, sans les dossiers. Aucune n'est encore décompressée.
    pub entries: Vec<Found<'a>>,
    /// Ce que cette version n'accepte pas, sans que l'archive soit abîmée : à dire après avoir lu ce qu'est le fichier.
    pub fault: Option<FormatError>,
}

/// Une entrée d'une archive ouverte.
#[derive(Clone)]
pub struct Found<'a> {
    pub name: &'a str,
    method: u16,
    crc: u32,
    /// La taille annoncée. [`Found::read`] la vérifie.
    pub size: usize,
    data: &'a [u8],
    /// Pourquoi elle ne se décompresse pas.
    fault: Option<FormatError>,
}

fn part(bytes: &[u8], start: usize, len: usize) -> Result<&[u8], FormatError> {
    let end = start.checked_add(len).ok_or(FormatError::Damaged)?;
    bytes.get(start..end).ok_or(FormatError::Damaged)
}

fn short_at(bytes: &[u8], at: usize) -> Result<u16, FormatError> {
    let part = part(bytes, at, 2)?;
    Ok(u16::from_le_bytes(
        part.try_into().map_err(|_| FormatError::Damaged)?,
    ))
}

fn long_at(bytes: &[u8], at: usize) -> Result<u32, FormatError> {
    let part = part(bytes, at, 4)?;
    Ok(u32::from_le_bytes(
        part.try_into().map_err(|_| FormatError::Damaged)?,
    ))
}

fn size_at(bytes: &[u8], at: usize) -> Result<usize, FormatError> {
    match long_at(bytes, at)? {
        // La vraie taille serait dans une extension ZIP64.
        u32::MAX => Err(FormatError::Unsupported),
        size => usize::try_from(size).map_err(|_| FormatError::Damaged),
    }
}

/// Les noms que Windows garde pour ses appareils, avec ou sans extension.
fn is_windows_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end();
    let numbered = |prefix: &str| {
        let rest = stem.get(prefix.len()..).filter(|rest| rest.len() == 1);
        rest.is_some_and(|rest| rest.as_bytes()[0].is_ascii_digit())
            && stem
                .get(..prefix.len())
                .is_some_and(|own| own.eq_ignore_ascii_case(prefix))
    };
    let known = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    known.iter().any(|known| stem.eq_ignore_ascii_case(known)) || numbered("com") || numbered("lpt")
}

/// Un nom simple : des morceaux d'ASCII séparés par `/`, qu'aucun système ne confond avec un autre ni avec un chemin.
fn is_simple(name: &str) -> bool {
    let is_plain = |byte: u8| (b' '..=b'~').contains(&byte) && !b"\\:*?\"<>|".contains(&byte);
    (1..=MAX_ENTRY_NAME).contains(&name.len())
        && name.bytes().all(is_plain)
        && name.split('/').all(|part| {
            // Windows ôte les points et les espaces de la fin. `.` et `..` en font partie.
            !part.is_empty() && !part.ends_with(['.', ' ']) && !is_windows_device(part)
        })
}

/// Vrai pour un nom de kyfTopo écrit autrement, ou pour ce qui se range dessous comme dans un dossier.
fn is_mistaken(name: &str) -> bool {
    let first = name.split('/').next().unwrap_or_default();
    entry::ALL.iter().any(|own| first.eq_ignore_ascii_case(own)) && !entry::ALL.contains(&name)
}

/// Lit la table d'une archive. Sans `fault`, toutes les tailles annoncées tiennent dans [`MAX_UNPACKED`].
///
/// # Errors
/// Une archive abîmée, ambiguë, ou d'une sorte qu'aucun format n'emploiera.
pub fn open(bytes: &[u8]) -> Result<Archive<'_>, FormatError> {
    // Le premier défaut seulement.
    let mut fault = (bytes.len() > MAX_FILE).then_some(FormatError::TooLarge(Excess::File));
    if long_at(bytes, 0) != Ok(LOCAL) {
        return Err(FormatError::NotKyftopo);
    }
    let end = bytes.len().checked_sub(END_SIZE).ok_or(FormatError::Damaged)?;
    if long_at(bytes, end)? != END {
        return Err(FormatError::Damaged);
    }
    let count = short_at(bytes, end + 10)?;
    if short_at(bytes, end + 4)? != 0 || short_at(bytes, end + 6)? != 0 || count == u16::MAX {
        return Err(FormatError::Unsupported);
    }
    if usize::from(count) > MAX_ENTRIES {
        fault = fault.or(Some(FormatError::TooLarge(Excess::Entries)));
    }
    let start = size_at(bytes, end + 16)?;
    // Un commentaire annoncé ne peut pas être là : la table finit le fichier.
    if short_at(bytes, end + 20)? != 0
        || short_at(bytes, end + 8)? != count
        || start.checked_add(size_at(bytes, end + 12)?) != Some(end)
    {
        return Err(FormatError::Damaged);
    }

    let mut entries = Vec::with_capacity(usize::from(count));
    let mut names = HashSet::with_capacity(usize::from(count));
    // La place de chaque entrée, son titre compris.
    let mut places = Vec::with_capacity(usize::from(count));
    let mut at = start;
    let mut unpacked = 0;
    for _ in 0..count {
        let header = part(bytes, at, CENTRAL_SIZE)?;
        if long_at(header, 0)? != CENTRAL {
            return Err(FormatError::Damaged);
        }
        let (flags, method) = (short_at(header, 8)?, short_at(header, 10)?);
        let own_fault = if flags & ENCRYPTED != 0 {
            Some(FormatError::Encrypted)
        } else if flags & !(LEVEL | DESCRIBED | UTF8) != 0 || ![STORED, DEFLATED].contains(&method) {
            Some(FormatError::Unsupported)
        } else {
            None
        };
        if short_at(header, 34)? != 0 {
            // Un autre volume.
            return Err(FormatError::Unsupported);
        }
        let crc = long_at(header, 16)?;
        let (packed, size) = (size_at(header, 20)?, size_at(header, 24)?);
        let name_len = usize::from(short_at(header, 28)?);
        let rest = usize::from(short_at(header, 30)?) + usize::from(short_at(header, 32)?);
        let offset = size_at(header, 42)?;
        let raw = part(bytes, at + CENTRAL_SIZE, name_len)?;
        at += CENTRAL_SIZE + name_len + rest;
        if at > end {
            return Err(FormatError::Damaged);
        }

        let name = std::str::from_utf8(raw);
        let name = name.map_err(|_| FormatError::EntryName(short(&String::from_utf8_lossy(raw))))?;
        if is_mistaken(name) {
            return Err(FormatError::EntryName(short(name)));
        }
        // Un dossier ne contient rien : il est vérifié comme les autres, puis oublié.
        let folder = name.strip_suffix('/').filter(|_| size == 0);
        if folder.is_some() && (packed, crc) != (0, 0) {
            return Err(FormatError::Damaged);
        }
        let name_fault = (!is_simple(folder.unwrap_or(name))).then(|| FormatError::EntryName(short(name)));
        fault = fault.or_else(|| own_fault.clone()).or(name_fault);
        // Windows confond les majuscules et les minuscules : deux noms qui n'ont que cela de différent sont le même.
        if !names.insert(name.to_lowercase()) {
            return Err(FormatError::DuplicateEntry(short(name)));
        }

        let local = part(bytes, offset, LOCAL_SIZE)?;
        let local_flags = short_at(local, 6)?;
        let is_described = flags & DESCRIBED != 0;
        let own = part(header, 16, 12)?;
        let said = part(local, 14, 12)?;
        // Si les tailles suivent les données, le titre peut les laisser à zéro.
        let same_sizes = said
            .chunks(4)
            .zip(own.chunks(4))
            .all(|(said, own)| said == own || is_described && said == [0; 4]);
        if long_at(local, 0)? != LOCAL
            || local_flags & (ENCRYPTED | DESCRIBED) != flags & (ENCRYPTED | DESCRIBED)
            || short_at(local, 8)? != method
            || usize::from(short_at(local, 26)?) != name_len
            || part(bytes, offset + LOCAL_SIZE, name_len)? != raw
            || !same_sizes
        {
            return Err(FormatError::Damaged);
        }
        let data_start = offset + LOCAL_SIZE + name_len + usize::from(short_at(local, 28)?);
        let data = part(bytes, data_start, packed)?;
        let data_end = data_start + packed;
        let described = if !is_described {
            0
        } else if long_at(bytes, data_end)? == DESCRIPTOR && part(bytes, data_end + 4, 12)? == own {
            16
        } else if part(bytes, data_end, 12)? == own {
            // La signature est facultative.
            12
        } else {
            return Err(FormatError::Damaged);
        };
        places.push((offset, data_end + described));

        unpacked += size;
        if unpacked > MAX_UNPACKED {
            fault = fault.or(Some(FormatError::TooLarge(Excess::Unpacked)));
        }
        if folder.is_none() {
            entries.push(Found {
                name,
                method,
                crc,
                size,
                data,
                fault: own_fault,
            });
        }
    }
    if at != end {
        return Err(FormatError::Damaged);
    }
    // Les entrées se suivent sans trou ni partage : rien ne se cache entre elles.
    places.sort_unstable();
    let mut next = 0;
    for (from, to) in places {
        if from != next {
            return Err(FormatError::Overlap);
        }
        next = to;
    }
    if next != start {
        return Err(FormatError::Overlap);
    }
    Ok(Archive { entries, fault })
}

impl Found<'_> {
    /// Son contenu, de `most` octets au plus.
    pub fn read(&self, name: &'static str, most: usize) -> Result<Vec<u8>, FormatError> {
        if self.size > most {
            return Err(FormatError::TooLarge(Excess::Entry(name)));
        }
        let mut content = Vec::new();
        self.unpack(|part| content.extend_from_slice(part))?;
        Ok(content)
    }

    /// La même, à garder sans la comprendre. Son contenu est contrôlé.
    pub fn keep(&self) -> Result<Entry, FormatError> {
        let mut kept = Entry {
            name: self.name.into(),
            method: self.method,
            crc: self.crc,
            size: self.size,
            data: self.data.into(),
        };
        if self.data.len() > self.size {
            // Compressée, elle est plus grosse : elle se range telle quelle, et sa taille décompressée la borne.
            let mut content = Vec::new();
            self.unpack(|part| content.extend_from_slice(part))?;
            (kept.method, kept.data) = (STORED, content.into());
        } else {
            self.unpack(|_| ())?;
        }
        Ok(kept)
    }

    /// Donne le contenu morceau par morceau. Il s'arrête dès qu'il dépasse la taille annoncée.
    fn unpack(&self, mut take: impl FnMut(&[u8])) -> Result<(), FormatError> {
        if let Some(fault) = &self.fault {
            return Err(fault.clone());
        }
        let mut crc = crc32fast::Hasher::new();
        if self.method == STORED {
            if self.data.len() != self.size {
                return Err(FormatError::Damaged);
            }
            crc.update(self.data);
            take(self.data);
        } else {
            let mut inflate = Decompress::new(false);
            let mut out = vec![0; 64 * 1024];
            let (mut read, mut written) = (0, 0);
            loop {
                let rest = self.data.get(read..).unwrap_or_default();
                let status = inflate.decompress(rest, &mut out, FlushDecompress::None);
                let status = status.map_err(|_| FormatError::Damaged)?;
                let now_read = usize::try_from(inflate.total_in()).map_err(|_| FormatError::Damaged)?;
                let now_written = usize::try_from(inflate.total_out()).map_err(|_| FormatError::Damaged)?;
                let part = out.get(..now_written - written).unwrap_or_default();
                if now_written > self.size {
                    return Err(FormatError::Damaged);
                }
                crc.update(part);
                take(part);
                let is_stuck = (now_read, now_written) == (read, written);
                (read, written) = (now_read, now_written);
                match status {
                    Status::StreamEnd => break,
                    // Plus rien n'entre ni ne sort : la fin manque.
                    _ if is_stuck => return Err(FormatError::Damaged),
                    _ => {}
                }
            }
            if (read, written) != (self.data.len(), self.size) {
                return Err(FormatError::Damaged);
            }
        }
        if crc.finalize() != self.crc {
            return Err(FormatError::Damaged);
        }
        Ok(())
    }
}

impl Entry {
    /// Une entrée non compressée.
    pub fn stored(name: &str, content: &[u8]) -> Self {
        Self {
            name: name.into(),
            method: STORED,
            crc: crc32fast::hash(content),
            size: content.len(),
            data: content.into(),
        }
    }

    /// Une entrée compressée, ou telle quelle si elle n'y perd rien.
    pub fn deflated(name: &str, content: &[u8]) -> Result<Self, FormatError> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
        let data = encoder.write_all(content).and_then(|()| encoder.finish());
        let data = data.map_err(|_| FormatError::NotWritten)?;
        let mut entry = Self::stored(name, content);
        if data.len() < content.len() {
            (entry.method, entry.data) = (DEFLATED, data.into());
        }
        Ok(entry)
    }
}

/// Une archive de ces entrées, dans cet ordre. Les mêmes entrées donnent les mêmes octets.
pub fn pack<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Result<Vec<u8>, FormatError> {
    fn long(size: usize) -> Result<[u8; 4], FormatError> {
        let size = u32::try_from(size).map_err(|_| FormatError::NotWritten)?;
        Ok(size.to_le_bytes())
    }
    fn small(size: usize) -> Result<[u8; 2], FormatError> {
        let size = u16::try_from(size).map_err(|_| FormatError::NotWritten)?;
        Ok(size.to_le_bytes())
    }
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    let mut count = 0;
    for entry in entries {
        let offset = out.len();
        let flags = if entry.name.is_ascii() { 0 } else { UTF8 };
        // Ce que les deux titres ont de commun, de la version nécessaire à la longueur du nom.
        let mut common = Vec::with_capacity(26);
        for value in [20, flags, entry.method, 0, DATE] {
            common.extend_from_slice(&value.to_le_bytes());
        }
        common.extend_from_slice(&entry.crc.to_le_bytes());
        common.extend_from_slice(&long(entry.data.len())?);
        common.extend_from_slice(&long(entry.size)?);
        common.extend_from_slice(&small(entry.name.len())?);
        common.extend_from_slice(&[0; 2]);

        out.extend_from_slice(&LOCAL.to_le_bytes());
        out.extend_from_slice(&common);
        out.extend_from_slice(entry.name.as_bytes());
        out.extend_from_slice(&entry.data);

        directory.extend_from_slice(&CENTRAL.to_le_bytes());
        directory.extend_from_slice(&20u16.to_le_bytes());
        directory.extend_from_slice(&common);
        // Ni commentaire, ni volume, ni attribut.
        directory.extend_from_slice(&[0; 10]);
        directory.extend_from_slice(&long(offset)?);
        directory.extend_from_slice(entry.name.as_bytes());
        count += 1;
    }
    let start = out.len();
    out.extend_from_slice(&directory);
    out.extend_from_slice(&END.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&small(count)?);
    out.extend_from_slice(&small(count)?);
    out.extend_from_slice(&long(directory.len())?);
    out.extend_from_slice(&long(start)?);
    out.extend_from_slice(&[0; 2]);
    Ok(out)
}
