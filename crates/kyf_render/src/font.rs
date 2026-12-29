//! La police donnée à `resvg` : celle de la scène, et aucune autre.

use kyf_scene::font::BYTES;
use resvg::usvg::{Font, FontData, FontKey, FontResolver};

/// Ne donne jamais que la police livrée : aucune police du système n'est lue.
pub struct Bundled;

impl FontResolver for Bundled {
    fn select_font(&self, _: &Font) -> Option<FontKey> {
        Some(FontKey(0))
    }

    fn select_fallback(&self, _: char, _: &Font, _: &[FontKey]) -> Option<FontKey> {
        None
    }

    fn load(&self, _: FontKey) -> Option<FontData> {
        Some(FontData::new(BYTES, 0))
    }
}
