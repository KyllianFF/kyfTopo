//! Cacher les adresses d'un schéma que l'on présente. Devant un public, rien ne se relit avant de partir : ce qui ressemble à une adresse
//! s'efface aussi, même si cela peut être autre chose. Un fichier exporté, lui, le signale et laisse choisir.

use super::written::{folded, like_addresses};
use super::{Hidden, Mask, Stand};
use kyf_model::{Document, ModelError};
use std::ops::Range;

/// Ce qui se lit à la place d'une adresse, dans un texte.
pub const VEIL: &str = "adresse masquée";
/// Combien de paires de chiffres a une adresse matérielle : celle d'une carte, puis celle d'une baie de stockage.
const PAIRS: std::ops::RangeInclusive<usize> = 6..=8;

/// Le même schéma, sans aucune adresse : celles des équipements et des ports s'en vont avec leur ligne ; dans un texte, [`VEIL`] les
/// remplace, adresses matérielles comprises.
///
/// # Errors
/// Un schéma déjà presque trop gros, que ces mots font déborder.
pub fn without_addresses(document: &Document) -> Result<Document, ModelError> {
    let mut mask = Mask::new(
        document,
        Hidden {
            names: false,
            addresses: true,
        },
    );
    mask.veils = true;
    mask.document(document)
}

impl Mask {
    /// Ce qui s'écrit à la place d'une valeur.
    pub(super) fn written(&self, stand: Stand) -> String {
        match stand {
            Stand::Address(_) if self.veils => VEIL.to_owned(),
            _ => stand.text(),
        }
    }

    /// Ce texte, dont les adresses connues sont déjà parties, sans ce qui ressemble encore à une adresse.
    pub(super) fn veiled(&self, text: String) -> String {
        let (signs, places) = folded(&text);
        let mut all = cards(&signs);
        all.extend(like_addresses(&signs, &self.starts));
        if all.is_empty() {
            return text;
        }
        all.sort_by_key(|own| (own.start, own.end));
        let (mut out, mut from) = (String::with_capacity(text.len()), 0);
        for own in all {
            if own.end <= from {
                continue;
            }
            if own.start >= from {
                out.push_str(&text[places[from]..places[own.start]]);
                out.push_str(VEIL);
            }
            from = own.end;
        }
        out.push_str(&text[places[from]..]);
        out
    }
}

/// Les adresses matérielles : « 02:00:5e:10:00:01 », « 02-00-5E-10-00-01 », « 0200.5e10.0001 ».
fn cards(text: &[char]) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let is_inside = at > 0 && text[at - 1].is_alphanumeric();
        match card_end(text, at).filter(|_| !is_inside) {
            Some(end) => {
                all.push(at..end);
                at = end;
            }
            None => at += 1,
        }
    }
    all
}

fn card_end(text: &[char], start: usize) -> Option<usize> {
    let run = |at: usize| {
        let signs = text.get(at..).unwrap_or_default().iter();
        signs.take_while(|sign| sign.is_ascii_hexdigit()).count()
    };
    let size = run(start);
    let mark = *text.get(start + size)?;
    let is_known = match size {
        2 => matches!(mark, ':' | '-' | ' '),
        4 => matches!(mark, '.' | ':' | '-'),
        _ => false,
    };
    if !is_known {
        return None;
    }
    let (mut count, mut end) = (1, start + size);
    while text.get(end) == Some(&mark) && run(end + 1) == size {
        count += 1;
        end += 1 + size;
    }
    let is_cut = text.get(end).is_some_and(|sign| sign.is_alphanumeric());
    let fits = if size == 2 {
        PAIRS.contains(&count)
    } else {
        count == 3
    };
    (fits && !is_cut).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn veil(text: &str) -> String {
        let mut mask = Mask::new(
            &Document::new("", Vec::new(), Vec::new()).unwrap(),
            Hidden {
                names: false,
                addresses: true,
            },
        );
        mask.veils = true;
        mask.text(text)
    }

    #[test]
    fn une_adresse_de_toute_sorte_s_efface_d_un_texte() {
        for (text, wanted) in [
            ("vers 10.0.99.1/24, porte", "vers adresse masquée, porte"),
            ("vers 2001:db8:77::1 puis", "vers adresse masquée puis"),
            ("carte 02:00:5E:10:00:01.", "carte adresse masquée."),
            ("carte 02-00-5e-10-00-01", "carte adresse masquée"),
            ("carte 0200.5e10.0001", "carte adresse masquée"),
            ("10.0.0.1, 10.0.0.2", "adresse masquée, adresse masquée"),
            // Un bout d'adresse aussi.
            ("sur 192.168.7", "sur adresse masquée"),
            ("10.0.0.x", "adresse masquée"),
            ("rien à cacher, baie 12-04", "rien à cacher, baie 12-04"),
            ("version 1.2.3, port 1/0/24", "version 1.2.3, port 1/0/24"),
        ] {
            assert_eq!(veil(text), wanted, "{text}");
        }
    }
}
