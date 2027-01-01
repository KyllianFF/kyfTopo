//! Les identifiants des nouveaux objets.

use kyf_model::{Document, ObjectId};
use std::collections::HashSet;
use std::hash::{BuildHasher, Hasher, RandomState};

/// Un tirage d'identifiants : 64 bits au hasard, jamais un compteur. Un numéro rendu par « Annuler » ne resservira donc pas
/// pour un autre objet.
#[derive(Clone, Debug)]
pub struct Ids(u64);

impl Ids {
    /// Un tirage différent à chaque fois.
    pub fn random() -> Self {
        Self(RandomState::new().build_hasher().finish())
    }

    /// Toujours le même tirage pour une même graine : pour les essais.
    pub fn seeded(seed: u64) -> Self {
        Self(seed)
    }

    /// Les identifiants que porte un document, des pages aux relations. Un nouveau doit les éviter tous.
    pub fn taken(document: &Document) -> HashSet<ObjectId> {
        let pages = document.pages().iter().map(|page| &page.id);
        let devices = document.devices().iter().map(|device| &device.id);
        let links = document.links().iter().map(|link| &link.id);
        let aggregates = document.aggregates().iter().map(|aggregate| &aggregate.id);
        let vlans = document.vlans().iter().map(|vlan| &vlan.id);
        let areas = document.areas().iter().map(|area| &area.id);
        let notes = document.notes().iter().map(|note| &note.id);
        let relations = document.relations().iter().map(|relation| &relation.id);
        // Un point ignoré peut citer un objet parti : il ne doit pas se mettre à parler d'un nouveau.
        let ignored = document.ignored().iter().flat_map(|own| &own.objects);
        let ignored = ignored.flat_map(|own| [&own.object].into_iter().chain(&own.port));
        pages
            .chain(devices)
            .chain(links)
            .chain(aggregates)
            .chain(vlans)
            .chain(areas)
            .chain(notes)
            .chain(relations)
            .chain(ignored)
            .cloned()
            .collect()
    }

    /// Un identifiant libre, de la même forme que ceux de kyfRev : `d_0k3x9…`. Il rejoint aussitôt ceux qui sont pris.
    pub fn draw(&mut self, prefix: &str, taken: &mut HashSet<ObjectId>) -> ObjectId {
        const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        loop {
            let mut rest = self.next();
            // Treize chiffres en base 36 suffisent à 64 bits.
            let mut text = [b'0'; 13];
            for digit in text.iter_mut().rev() {
                *digit = DIGITS[(rest % 36) as usize];
                rest /= 36;
            }
            let text: String = text.into_iter().map(char::from).collect();
            let id = ObjectId::new(format!("{prefix}_{text}"));
            if taken.insert(id.clone()) {
                return id;
            }
        }
    }

    /// SplitMix64 : chaque nombre de 64 bits sort une fois avant de revenir. La recherche d'un identifiant libre finit donc.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }
}
