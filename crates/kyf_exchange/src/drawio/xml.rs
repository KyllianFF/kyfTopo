//! Le XML d'un fichier draw.io, lu avec des bornes.
//!
//! Un premier passage, sans rien garder en mémoire, compte les éléments, les niveaux et les attributs. Le lecteur de XML ne voit donc
//! que ce qu'il lit vite. Aucune entité ne se définit : seules valent les cinq du XML et les numériques.

use super::ImportError;
use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use flate2::{Decompress, FlushDecompress, Status};

/// Éléments d'un fichier, pages comprises.
pub const MAX_ELEMENTS: usize = 400_000;
/// Éléments les uns dans les autres.
const MAX_DEPTH: usize = 128;
/// Attributs d'un élément. Le lecteur compare chacun à tous les autres.
const MAX_ATTRIBUTES: usize = 256;
/// Espaces de noms d'un fichier : le lecteur les recopie d'un élément à l'autre.
const MAX_NAMESPACES: usize = 64;
/// Octets d'un attribut.
const MAX_ATTRIBUTE: usize = 1024 * 1024;
/// Octets d'un attribut qui porte une image, ou le schéma entier que kyfRev joint à son export.
const MAX_LARGE_ATTRIBUTE: usize = 28 * 1024 * 1024;
/// Octets d'une page décompressée.
const MAX_PAGE: usize = 32 * 1024 * 1024;
/// Octets de toutes les pages décompressées.
const MAX_UNPACKED: usize = 128 * 1024 * 1024;
/// Au-delà de cette taille, une page ne sort pas plus de [`MAX_RATIO`] octets pour un.
const RATIO_FROM: usize = 1024 * 1024;
const MAX_RATIO: usize = 100;

/// Ce qu'un fichier peut encore prendre.
pub struct Budget {
    elements: usize,
    namespaces: usize,
    unpacked: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            elements: MAX_ELEMENTS,
            namespaces: MAX_NAMESPACES,
            unpacked: MAX_UNPACKED,
        }
    }
}

impl Budget {
    /// Lit un fichier d'une archive. Ses espaces de noms ne se recopient qu'en lui.
    pub fn parse_part<'a>(
        &mut self,
        text: &'a str,
        page: Option<usize>,
    ) -> Result<roxmltree::Document<'a>, ImportError> {
        self.namespaces = MAX_NAMESPACES;
        self.parse(text, page)
    }

    /// Compte des octets sortis d'une archive sans y être compressés.
    pub fn take(&mut self, count: usize) -> Result<(), ImportError> {
        let left = self.unpacked.checked_sub(count).filter(|_| count <= MAX_PAGE);
        self.unpacked = left.ok_or(ImportError::TooMuchUnpacked)?;
        Ok(())
    }

    /// Lit un texte XML. `page` : la page du fichier, à partir de 1, s'il en vient.
    pub fn parse<'a>(
        &mut self,
        text: &'a str,
        page: Option<usize>,
    ) -> Result<roxmltree::Document<'a>, ImportError> {
        self.check(text)?;
        let options = roxmltree::ParsingOptions {
            allow_dtd: false,
            // Un texte entre deux éléments compte aussi.
            nodes_limit: (3 * MAX_ELEMENTS) as u32,
            ..roxmltree::ParsingOptions::default()
        };
        roxmltree::Document::parse_with_options(text, options).map_err(|error| match error {
            roxmltree::Error::DtdDetected => ImportError::Doctype,
            roxmltree::Error::NodesLimitReached | roxmltree::Error::AttributesLimitReached => {
                ImportError::TooComplex
            }
            error => ImportError::Unreadable {
                page,
                line: error.pos().row as usize,
                column: error.pos().col as usize,
                detail: sort_of(&error),
            },
        })
    }

    /// Compte avant de lire. Un texte mal formé passe : c'est au lecteur de dire où.
    fn check(&mut self, text: &str) -> Result<(), ImportError> {
        let bytes = text.as_bytes();
        let after = |from: usize, end: &str| text.get(from..)?.find(end).map(|at| from + at + end.len());
        let (mut at, mut depth) = (0, 0_usize);
        while let Some(start) = bytes[at..].iter().position(|byte| *byte == b'<') {
            let start = at + start;
            let rest = &bytes[start..];
            let is_end_tag = rest.starts_with(b"</");
            if !is_end_tag {
                self.elements = self.elements.checked_sub(1).ok_or(ImportError::TooComplex)?;
            }
            let next = if is_end_tag {
                depth = depth.saturating_sub(1);
                after(start, ">")
            } else if rest.starts_with(b"<!--") {
                after(start + 4, "-->")
            } else if rest.starts_with(b"<![CDATA[") {
                after(start, "]]>")
            } else if rest.starts_with(b"<!") {
                return Err(ImportError::Doctype);
            } else if rest.starts_with(b"<?") {
                after(start, "?>")
            } else {
                let tag = self.tag(text, start)?;
                if tag.is_some_and(|(_, is_empty)| !is_empty) {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return Err(ImportError::TooComplex);
                    }
                }
                tag.map(|(end, _)| end)
            };
            let Some(next) = next else { break };
            at = next;
        }
        Ok(())
    }

    /// La fin de la balise qui commence à `start`, et vrai si elle se ferme elle-même. `None` si elle ne finit pas.
    fn tag(&mut self, text: &str, start: usize) -> Result<Option<(usize, bool)>, ImportError> {
        let bytes = text.as_bytes();
        let (mut at, mut name_from, mut attributes) = (start + 1, start + 1, 0);
        while let Some(byte) = bytes.get(at) {
            match byte {
                b'>' => return Ok(Some((at + 1, bytes[at - 1] == b'/'))),
                b'"' | b'\'' => {
                    let from = at + 1;
                    let Some(len) = bytes[from..].iter().position(|other| other == byte) else {
                        return Ok(None);
                    };
                    let name = text.get(name_from..at).unwrap_or_default();
                    let name = name.trim_end().trim_end_matches('=');
                    let name = name.split_whitespace().next_back().unwrap_or_default();
                    attributes += 1;
                    if name.starts_with("xmlns") {
                        self.namespaces = self.namespaces.checked_sub(1).ok_or(ImportError::TooComplex)?;
                    }
                    if attributes > MAX_ATTRIBUTES
                        || (len > MAX_ATTRIBUTE && !is_large(name, text, from, len))
                    {
                        return Err(ImportError::TooComplex);
                    }
                    at = from + len + 1;
                    name_from = at;
                }
                _ => at += 1,
            }
        }
        Ok(None)
    }

    /// Le XML d'une page écrite en texte : en base 64, compressée, puis codée comme une adresse. D'anciens fichiers n'ont que le dernier
    /// codage, ou aucun.
    pub fn unpack(&mut self, text: &str, page: usize) -> Result<String, ImportError> {
        let broken = || ImportError::BrokenPage(page);
        let text = text.trim();
        if text.starts_with('<') {
            return Ok(text.to_owned());
        }
        if text.starts_with("%3C") || text.starts_with("%3c") {
            return percent_decoded(text).ok_or_else(broken);
        }
        let packed: Vec<u8> = text.bytes().filter(|byte| !byte.is_ascii_whitespace()).collect();
        let config = GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
        let packed = GeneralPurpose::new(&STANDARD, config).decode(packed);
        let xml = self.inflate(&packed.map_err(|_| broken())?, page)?;
        let xml = String::from_utf8(xml).map_err(|_| broken())?;
        Ok(percent_decoded(&xml).unwrap_or(xml))
    }

    /// Compte ce qui sort vraiment, et s'arrête à la première borne.
    pub fn inflate(&mut self, packed: &[u8], page: usize) -> Result<Vec<u8>, ImportError> {
        let broken = || ImportError::BrokenPage(page);
        let mut inflate = Decompress::new(false);
        let mut out = Vec::new();
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let read = usize::try_from(inflate.total_in()).map_err(|_| broken())?;
            let written = inflate.total_out();
            let rest = packed.get(read..).unwrap_or_default();
            let status = inflate.decompress(rest, &mut buffer, FlushDecompress::None);
            let status = status.map_err(|_| broken())?;
            let count = usize::try_from(inflate.total_out() - written).map_err(|_| broken())?;
            out.extend_from_slice(buffer.get(..count).unwrap_or_default());
            self.unpacked = self
                .unpacked
                .checked_sub(count)
                .ok_or(ImportError::TooMuchUnpacked)?;
            if out.len() > MAX_PAGE || (out.len() > RATIO_FROM && out.len() / MAX_RATIO > packed.len()) {
                return Err(ImportError::TooMuchUnpacked);
            }
            if status == Status::StreamEnd {
                return Ok(out);
            }
            if count == 0 && inflate.total_in() == read as u64 {
                // Il manque la suite.
                return Err(broken());
            }
        }
    }
}

/// La sorte d'une erreur, comme `UnknownEntityReference`. Son message, lui, peut citer le fichier, donc un secret qui y est écrit.
fn sort_of(error: &roxmltree::Error) -> String {
    let text = format!("{error:?}");
    text.chars().take_while(char::is_ascii_alphanumeric).collect()
}

/// Vrai pour un grand attribut attendu.
fn is_large(name: &str, text: &str, from: usize, len: usize) -> bool {
    let value = text.get(from..from + len).unwrap_or_default();
    len <= MAX_LARGE_ATTRIBUTE && (name == "kyfrev" || value.contains("data:image/"))
}

/// Un texte codé comme une adresse. `None` s'il ne l'est pas.
fn percent_decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        out.push(if byte == b'%' {
            let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
            u8::try_from(digit(bytes.next())? * 16 + digit(bytes.next())?).ok()?
        } else {
            byte
        });
    }
    String::from_utf8(out).ok()
}
