//! Les textes : ce que l'on en garde, et comment ils se cherchent.

/// Vrai pour un blanc, un caractère de contrôle, et un signe invisible : ceux de sens d'écriture feraient lire un nom à
/// l'envers, les autres donneraient deux noms pareils à l'œil.
fn is_blank(one: char) -> bool {
    one.is_whitespace()
        || one.is_control()
        || matches!(one, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Le texte sur une seule ligne, comme il est lu dans un fichier : les blancs et les signes qui ne se voient pas y font un seul
/// espace, et aucun aux deux bouts.
pub fn one_line(text: &str) -> String {
    let words = text.split(is_blank).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// Le texte tel qu'il se cherche : en minuscules, sans accents. Couvre les lettres latines d'Europe de l'Ouest.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        match letter {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            // Les accents écrits à part, comme les rendent certains systèmes.
            '\u{300}'..='\u{36f}' => {}
            _ => out.push(letter),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_texte_tient_sur_une_ligne_et_se_voit_en_entier() {
        for (text, line) in [
            ("SW-Core", "SW-Core"),
            ("  SW \t Core\r\n2 ", "SW Core 2"),
            ("SW\u{200b}\u{a0}Core\u{202e}", "SW Core"),
            ("\u{0}\u{7f}\u{feff}", ""),
            ("", ""),
        ] {
            assert_eq!(one_line(text), line);
        }
    }

    #[test]
    fn un_texte_se_cherche_sans_casse_ni_accents() {
        assert_eq!(fold("Répartiteur de CŒUR"), "repartiteur de coeur");
        assert_eq!(fold("e\u{301}te\u{301}"), "ete");
    }
}
