//! Les polices jointes au PDF, réduites aux signes que les feuilles écrivent.
//!
//! Un signe du fichier vaut un dessin et le texte qu'il écrit. Le même dessin qui écrit deux textes y est deux fois : copié, chacun rend
//! le sien. La police ne garde ni son nom complet, ni sa table des caractères : rien n'y parle d'un signe que l'on ne voit pas.

use super::objects::{File, Number, utf16};
use crate::RenderError;
use kyf_scene::font::Face;
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::types::{GlyphId, Tag};
use skrifa::{FontRef, MetadataProvider};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Le tiret qu'un signe absent de la police laisse à sa place.
const MISSING: u32 = 0;
/// Signes d'une même liste, au plus : au-delà, des programmes refusent la table.
const BLOCK: usize = 100;

/// Une police et les signes employés.
pub struct Used {
    face: Face,
    /// Son numéro dans le fichier.
    pub number: usize,
    /// Dessin et texte de chaque signe, à partir du signe 1.
    signs: Vec<(u32, String)>,
    ranks: HashMap<(u32, String), u16>,
    /// Largeur de chaque dessin, pour une taille de 1.
    widths: HashMap<u32, f64>,
}

impl Used {
    pub fn new(face: Face, number: usize) -> Self {
        Self {
            face,
            number,
            signs: Vec::new(),
            ranks: HashMap::new(),
            widths: HashMap::new(),
        }
    }

    pub fn face(&self) -> Face {
        self.face
    }

    /// Le signe qui dessine ceci et écrit ce texte, et sa largeur pour une taille de 1. `None` : il y en a trop.
    pub fn sign(&mut self, glyph: u32, text: &str) -> Option<(u16, f64)> {
        let width = *self
            .widths
            .entry(glyph)
            .or_insert_with(|| width(self.face, glyph));
        let key = (glyph, text.to_owned());
        if let Some(rank) = self.ranks.get(&key) {
            return Some((*rank, width));
        }
        let rank = u16::try_from(self.signs.len() + 1).ok()?;
        self.signs.push(key.clone());
        self.ranks.insert(key, rank);
        Some((rank, width))
    }

    /// Écrit la police, à son numéro.
    pub fn write(&self, file: &mut File) -> Result<(), RenderError> {
        let glyphs: Vec<u32> = [MISSING]
            .into_iter()
            .chain(self.signs.iter().map(|(glyph, _)| *glyph))
            .collect();
        let (bytes, metrics) = subset(self.face, &glyphs).ok_or(RenderError::Font)?;
        let data = file.stream(&format!("/Length1 {}", bytes.len()), &bytes)?;
        let name = format!("{}+{}", tag(&bytes), metrics.name);
        let [left, bottom, right, top] = metrics.bounds;
        let describe = file.add(format!(
            "<</Type/FontDescriptor/FontName/{name}/Flags 4/FontBBox[{left} {bottom} {right} {top}]/ItalicAngle 0/Ascent {}/Descent {}\
             /CapHeight {}/StemV {}/FontFile2 {data} 0 R>>",
            metrics.ascent,
            metrics.descent,
            metrics.capital,
            if self.face == Face::Strong { 120 } else { 80 }
        ));
        let widths: String = glyphs
            .iter()
            .map(|glyph| format!("{} ", Number(width(self.face, *glyph) * 1_000.0)))
            .collect();
        let inner = file.add(format!(
            "<</Type/Font/Subtype/CIDFontType2/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>\
             /FontDescriptor {describe} 0 R/CIDToGIDMap/Identity/W[0[{}]]>>",
            widths.trim_end()
        ));
        let map = file.stream("", self.map().as_bytes())?;
        file.set(
            self.number,
            format!(
                "<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H/DescendantFonts[{inner} 0 R]/ToUnicode {map} 0 R>>"
            ),
        );
        Ok(())
    }

    /// Ce qu'écrit chaque signe : de quoi chercher et copier.
    fn map(&self) -> String {
        let mut out = String::from(
            "/CIDInit/ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo<</Registry(Adobe)/Ordering(UCS)/Supplement 0>>def\n\
             /CMapName/Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000><FFFF>\nendcodespacerange\n",
        );
        let said: Vec<(usize, &str)> = self
            .signs
            .iter()
            .enumerate()
            .filter(|(_, (_, text))| !text.is_empty())
            .map(|(rank, (_, text))| (rank + 1, &**text))
            .collect();
        for block in said.chunks(BLOCK) {
            let _ = writeln!(out, "{} beginbfchar", block.len());
            for (sign, text) in block {
                let _ = writeln!(out, "<{sign:04X}><{}>", utf16(text, false));
            }
            out.push_str("endbfchar\n");
        }
        out.push_str("endcmap\nCMapName currentdict/CMap defineresource pop\nend\nend\n");
        out
    }
}

fn width(face: Face, glyph: u32) -> f64 {
    let Ok(font) = FontRef::new(face.bytes()) else {
        return 0.0;
    };
    let metrics = font.glyph_metrics(Size::new(1.0), LocationRef::default());
    metrics.advance_width(GlyphId::new(glyph)).map_or(0.0, f64::from)
}

/// Six lettres, tirées des octets : deux réductions d'une même police ne portent pas le même nom.
fn tag(bytes: &[u8]) -> String {
    let mut hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let letters = (0..6).map(|_| {
        let letter = b'A' + (hash % 26) as u8;
        hash /= 26;
        char::from(letter)
    });
    letters.collect()
}

/// Ce que le PDF dit d'une police, pour mille unités.
struct Metrics {
    name: String,
    bounds: [i32; 4],
    ascent: i32,
    descent: i32,
    capital: i32,
}

/// Deux octets à cette place, puis quatre.
fn short(bytes: &[u8], at: usize) -> Option<u16> {
    let own = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(own.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    let own = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(own.try_into().ok()?))
}

/// Une police TrueType qui n'a que ces dessins, dans cet ordre, et ceux dont ils sont faits. `None` : elle n'est pas lisible.
fn subset(face: Face, glyphs: &[u32]) -> Option<(Vec<u8>, Metrics)> {
    let font = FontRef::new(face.bytes()).ok()?;
    let table = |tag: &[u8; 4]| font.table_data(Tag::new(tag)).map(|data| data.as_bytes());
    let (head, hhea, maxp) = (table(b"head")?, table(b"hhea")?, table(b"maxp")?);
    let (loca, glyf, hmtx) = (table(b"loca")?, table(b"glyf")?, table(b"hmtx")?);
    let is_long = short(head, 50)? != 0;
    let place = |glyph: u32| {
        let at = glyph as usize;
        if is_long {
            long(loca, at * 4).map(|place| place as usize)
        } else {
            short(loca, at * 2).map(|place| usize::from(place) * 2)
        }
    };
    let drawing = |glyph: u32| glyf.get(place(glyph)?..place(glyph + 1)?);

    // Un « é » peut être fait d'un « e » et d'un accent : ils suivent, à la fin.
    let mut all = glyphs.to_vec();
    let mut ranks: HashMap<u32, u16> = HashMap::new();
    for (rank, glyph) in all.iter().enumerate() {
        ranks.entry(*glyph).or_insert(u16::try_from(rank).ok()?);
    }
    let mut drawings: Vec<Vec<u8>> = Vec::new();
    while let Some(glyph) = all.get(drawings.len()).copied() {
        let mut own = drawing(glyph)?.to_vec();
        for at in parts(&own)? {
            let part = u32::from(short(&own, at)?);
            let rank = match ranks.get(&part) {
                Some(rank) => *rank,
                None => {
                    let rank = u16::try_from(all.len()).ok()?;
                    all.push(part);
                    ranks.insert(part, rank);
                    rank
                }
            };
            own.get_mut(at..at + 2)?.copy_from_slice(&rank.to_be_bytes());
        }
        drawings.push(own);
    }

    let count = u16::try_from(all.len()).ok()?;
    let (mut new_glyf, mut new_loca, mut new_hmtx) = (Vec::new(), Vec::new(), Vec::new());
    let full = usize::from(short(hhea, 34)?);
    for (glyph, own) in all.iter().zip(&drawings) {
        new_loca.extend(u32::try_from(new_glyf.len()).ok()?.to_be_bytes());
        new_glyf.extend(own);
        new_glyf.resize(new_glyf.len().next_multiple_of(4), 0);
        let at = *glyph as usize;
        // Les derniers dessins d'une police à chasse fixe partagent la largeur du dernier qui en a une.
        new_hmtx.extend(short(hmtx, at.min(full.checked_sub(1)?) * 4)?.to_be_bytes());
        let bearing = if at < full {
            at * 4 + 2
        } else {
            full * 4 + (at - full) * 2
        };
        new_hmtx.extend(short(hmtx, bearing)?.to_be_bytes());
    }
    new_loca.extend(u32::try_from(new_glyf.len()).ok()?.to_be_bytes());
    let changed = |table: &[u8], changes: &[(usize, [u8; 2])]| {
        let mut own = table.to_vec();
        for (at, value) in changes {
            own.get_mut(*at..*at + 2)?.copy_from_slice(value);
        }
        Some(own)
    };
    // La somme de contrôle du fichier se calcule sur zéro, puis s'écrit à sa place.
    let new_head = changed(head, &[(8, [0; 2]), (10, [0; 2]), (50, [0, 1])])?;
    let mut tables = vec![
        (*b"glyf", new_glyf),
        (*b"head", new_head),
        (*b"hhea", changed(hhea, &[(34, count.to_be_bytes())])?),
        (*b"hmtx", new_hmtx),
        (*b"loca", new_loca),
        (*b"maxp", changed(maxp, &[(4, count.to_be_bytes())])?),
    ];
    // De quoi caler les traits sur les pixels d'un écran.
    for name in [b"cvt ", b"fpgm", b"prep"] {
        tables.extend(table(name).map(|own| (*name, own.to_vec())));
    }
    tables.sort_by_key(|(name, _)| *name);

    let metrics = font.metrics(Size::unscaled(), LocationRef::default());
    let unit = 1_000.0 / f32::from(metrics.units_per_em);
    let scaled = |value: f32| (value * unit).round() as i32;
    let bounds = metrics.bounds?;
    Some((
        assembled(&tables)?,
        Metrics {
            name: format!(
                "{}-{}",
                face.family().replace(' ', ""),
                if face == Face::Strong {
                    "SemiBold"
                } else {
                    "Regular"
                }
            ),
            bounds: [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(scaled),
            ascent: scaled(metrics.ascent),
            descent: scaled(metrics.descent),
            capital: scaled(metrics.cap_height.unwrap_or(metrics.ascent)),
        },
    ))
}

/// Où sont écrits les numéros des dessins dont celui-ci est fait. Aucun pour un dessin simple.
fn parts(drawing: &[u8]) -> Option<Vec<usize>> {
    let mut all = Vec::new();
    // Un espace n'a pas de dessin. Un nombre négatif de contours : il est fait d'autres.
    if drawing.is_empty() || short(drawing, 0)? < 0x8000 {
        return Some(all);
    }
    let mut at = 10;
    loop {
        let flags = short(drawing, at)?;
        all.push(at + 2);
        let is_set = |bit: u16| flags & bit != 0;
        at += 4 + if is_set(0x0001) { 4 } else { 2 };
        at += match (is_set(0x0008), is_set(0x0040), is_set(0x0080)) {
            (true, ..) => 2,
            (_, true, _) => 4,
            (.., true) => 8,
            _ => 0,
        };
        if !is_set(0x0020) {
            return Some(all);
        }
    }
}

/// La somme de contrôle d'une table.
fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0, |sum: u32, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// Le fichier de police : sa liste de tables, puis les tables.
fn assembled(tables: &[([u8; 4], Vec<u8>)]) -> Option<Vec<u8>> {
    let count = u16::try_from(tables.len()).ok()?;
    let power = count.checked_ilog2()?;
    let range = 16_u16 << power;
    let mut out = vec![0, 1, 0, 0];
    for value in [count, range, power as u16, count * 16 - range] {
        out.extend(value.to_be_bytes());
    }
    let mut at = 12 + 16 * tables.len();
    let mut head = 0;
    for (name, own) in tables {
        if name == b"head" {
            head = at;
        }
        out.extend(name);
        out.extend(checksum(own).to_be_bytes());
        out.extend(u32::try_from(at).ok()?.to_be_bytes());
        out.extend(u32::try_from(own.len()).ok()?.to_be_bytes());
        at += own.len().next_multiple_of(4);
    }
    for (_, own) in tables {
        out.extend(own);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let whole = 0xb1b0_afba_u32.wrapping_sub(checksum(&out));
    out.get_mut(head + 8..head + 12)?
        .copy_from_slice(&whole.to_be_bytes());
    Some(out)
}
