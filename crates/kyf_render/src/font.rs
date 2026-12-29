//! Les polices données à `resvg` : celles de la scène, et aucune autre.

use kyf_scene::font::Face;
use resvg::usvg::{Font, FontData, FontFamily, FontKey, FontResolver};

/// Ne donne jamais que les polices livrées : aucune police du système n'est lue.
pub struct Bundled;

impl FontResolver for Bundled {
    fn select_font(&self, font: &Font) -> Option<FontKey> {
        let wanted = |face: &Face| {
            face.weight() == font.weight()
                && font
                    .families()
                    .iter()
                    .any(|family| matches!(family, FontFamily::Named(name) if name == face.family()))
        };
        Some(FontKey(Face::ALL.iter().position(wanted)? as u64))
    }

    fn select_fallback(&self, _: char, _: &Font, _: &[FontKey]) -> Option<FontKey> {
        None
    }

    fn load(&self, key: FontKey) -> Option<FontData> {
        let face = Face::ALL.get(key.0 as usize)?;
        Some(FontData::new(face.bytes(), 0))
    }
}
