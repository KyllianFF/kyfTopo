//! L'archive d'un fichier Visio : des noms, et de quoi en sortir un fichier à la fois, en mémoire.
//!
//! Ce n'est pas le lecteur de `.kyftopo` : celui-ci n'accepte que ce que kyfTopo écrit (noms simples, aucun trou, rien d'autre), et il est
//! dans une couche que les échanges n'emploient pas. Les règles de méfiance, elles, sont les mêmes.

use super::ImportError;
use crate::drawio::xml::Budget;
use std::collections::HashMap;
use std::ops::Range;

/// Fichiers d'une archive, au plus.
const MAX_ENTRIES: usize = 10_000;
/// Octets d'un nom, au plus, comme pour `.kyftopo`.
const MAX_NAME: usize = 200;
/// Le commentaire d'une archive, au plus : sa taille tient sur deux octets.
const MAX_COMMENT: usize = 0xffff;

const LOCAL: [u8; 4] = *b"PK\x03\x04";
const CENTRAL: [u8; 4] = *b"PK\x01\x02";
const END: [u8; 4] = *b"PK\x05\x06";
const LOCAL_SIZE: usize = 30;
const CENTRAL_SIZE: usize = 46;
const END_SIZE: usize = 22;
/// L'entrée est chiffrée, seule ou avec le sommaire.
const ENCRYPTED: u16 = 1 | 1 << 6 | 1 << 13;

struct Entry {
    /// Ses octets, encore compressés.
    data: Range<usize>,
    is_packed: bool,
    crc: u32,
    size: usize,
}

/// Une archive dont le sommaire est lu et vérifié.
pub struct Archive<'a> {
    bytes: &'a [u8],
    /// Par nom, en minuscules : deux noms qui n'en diffèrent que là sont le même.
    entries: HashMap<String, Entry>,
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_le_bytes(two.try_into().ok()?)))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(four.try_into().ok()?)).ok()
}

/// Un nom qui ne pourrait pas sortir d'un dossier, s'il servait un jour de chemin.
fn is_plain(name: &str) -> bool {
    let is_odd = |one: char| one.is_control() || matches!(one, '\\' | ':');
    !name.starts_with('/')
        && !name.contains(is_odd)
        && name.split('/').all(|part| part != ".." && part != ".")
}

impl<'a> Archive<'a> {
    /// Lit le sommaire. Rien n'est décompressé.
    pub fn open(bytes: &'a [u8]) -> Result<Self, ImportError> {
        let damaged = ImportError::Damaged;
        // Le sommaire est annoncé tout à la fin, avant un commentaire qui va jusqu'au bout.
        let first = bytes.len().saturating_sub(END_SIZE + MAX_COMMENT);
        let last = bytes.len().checked_sub(END_SIZE).ok_or(damaged.clone())?;
        let is_end = |at: &usize| {
            bytes[*at..].starts_with(&END) && short(bytes, at + 20) == Some(bytes.len() - at - END_SIZE)
        };
        let end = (first..=last).rev().find(is_end).ok_or(damaged.clone())?;
        let field = |at: usize| short(bytes, end + at).ok_or(ImportError::Damaged);
        let (disk, count) = (field(4)?, field(10)?);
        let (size, start) = (long(bytes, end + 12), long(bytes, end + 16));
        let (Some(size), Some(start)) = (size, start) else {
            return Err(damaged);
        };
        if disk != 0 || field(6)? != 0 || field(8)? != count {
            return Err(ImportError::Unsupported);
        }
        // Ces valeurs annoncent une archive ZIP64.
        if count == 0xffff || size == 0xffff_ffff || start == 0xffff_ffff {
            return Err(ImportError::Unsupported);
        }
        if count > MAX_ENTRIES {
            return Err(ImportError::Drawing(crate::drawio::ImportError::TooComplex));
        }
        if start.checked_add(size).is_none_or(|stop| stop > end) {
            return Err(damaged);
        }

        let mut entries = HashMap::with_capacity(count);
        let mut places = Vec::with_capacity(count);
        let mut at = start;
        for _ in 0..count {
            let (name, entry, place, next) = entry(bytes, at, start)?;
            places.push(place);
            at = next;
            if entries.insert(name.to_ascii_lowercase(), entry).is_some() {
                return Err(ImportError::Trapped);
            }
        }
        if at != start + size {
            return Err(damaged);
        }
        // Deux entrées qui partagent des octets : un petit fichier peut ainsi en cacher un immense.
        places.sort_unstable_by_key(|place: &Range<usize>| place.start);
        if places.windows(2).any(|two| two[0].end > two[1].start) {
            return Err(ImportError::Trapped);
        }
        Ok(Self { bytes, entries })
    }

    /// Vrai si ce fichier y est.
    pub fn has(&self, name: &str) -> bool {
        self.entries.contains_key(&name.to_ascii_lowercase())
    }

    /// Tous les noms, en minuscules, sans ordre.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Sort un fichier. `None` s'il n'y est pas. Seuls comptent les octets qui sortent vraiment, jamais la taille annoncée.
    pub fn read(&self, name: &str, budget: &mut Budget) -> Result<Option<String>, ImportError> {
        let Some(entry) = self.entries.get(&name.to_ascii_lowercase()) else {
            return Ok(None);
        };
        let packed = self.bytes.get(entry.data.clone()).ok_or(ImportError::Damaged)?;
        let bytes = if entry.is_packed {
            let unpacked = budget.inflate(packed, 0);
            unpacked.map_err(|error| match error {
                crate::drawio::ImportError::BrokenPage(_) => ImportError::Damaged,
                error => ImportError::Drawing(error),
            })?
        } else {
            budget.take(packed.len()).map_err(ImportError::Drawing)?;
            packed.to_vec()
        };
        if bytes.len() != entry.size || crc32fast::hash(&bytes) != entry.crc {
            return Err(ImportError::Damaged);
        }
        let bytes = bytes
            .strip_prefix(b"\xef\xbb\xbf")
            .map(<[u8]>::to_vec)
            .unwrap_or(bytes);
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| ImportError::Damaged)
    }
}

/// L'entrée du sommaire à cette place : son nom, elle-même, tous ses octets, et où commence la suivante.
fn entry(
    bytes: &[u8],
    at: usize,
    summary: usize,
) -> Result<(String, Entry, Range<usize>, usize), ImportError> {
    let damaged = ImportError::Damaged;
    let own = bytes.get(at..).unwrap_or_default();
    if !own.starts_with(&CENTRAL) {
        return Err(damaged);
    }
    let half = |at: usize| short(own, at).ok_or(ImportError::Damaged);
    let word = |at: usize| long(own, at).ok_or(ImportError::Damaged);
    let (flags, method) = (half(8)?, half(10)?);
    let (crc, packed, size, start) = (word(16)?, word(20)?, word(24)?, word(42)?);
    let name_end = CENTRAL_SIZE + half(28)?;
    let name = own.get(CENTRAL_SIZE..name_end).ok_or(ImportError::Damaged)?;
    let next = at + name_end + half(30)? + half(32)?;
    if flags & usize::from(ENCRYPTED) != 0 || ![0, 8].contains(&method) || half(34)? != 0 {
        return Err(ImportError::Unsupported);
    }
    if [packed, size, start].contains(&0xffff_ffff) {
        return Err(ImportError::Unsupported);
    }
    if name.len() > MAX_NAME {
        return Err(ImportError::Drawing(crate::drawio::ImportError::TooComplex));
    }
    let text = std::str::from_utf8(name).ok().filter(|name| is_plain(name));
    let text = text.ok_or(ImportError::Trapped)?.to_owned();

    // Le même nom devant ses octets : sinon, un autre programme lirait un autre fichier.
    let local = bytes.get(start..).unwrap_or_default();
    let (Some(name_size), Some(extra), true) =
        (short(local, 26), short(local, 28), local.starts_with(&LOCAL))
    else {
        return Err(damaged);
    };
    if local.get(LOCAL_SIZE..LOCAL_SIZE + name_size) != Some(name) || short(local, 8) != Some(method) {
        return Err(ImportError::Trapped);
    }
    let from = start + LOCAL_SIZE + name_size + extra;
    let to = from
        .checked_add(packed)
        .filter(|to| *to <= summary)
        .ok_or(damaged)?;
    let entry = Entry {
        data: from..to,
        is_packed: method == 8,
        crc: u32::try_from(crc).unwrap_or_default(),
        size,
    };
    Ok((text, entry, start..to, next))
}
