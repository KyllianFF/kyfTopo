//! Les noms de fichier.

use std::hash::{BuildHasher, Hasher, RandomState};

/// Un nom proposé, au plus, en caractères et sans l'extension. Il en reste assez pour elle et pour « (2) ».
const MAX_STEM: usize = 120;
/// Ce qui remplace un signe interdit.
const STAND_IN: char = '-';
/// Pour un titre dont il ne reste rien.
const UNTITLED: &str = "Schéma";

/// Les temporaires, comme dans kyfRev : ses analyses et ses sauvegardes les ignorent déjà.
const TEMPORARY: [&str; 2] = [".ecriture-", ".tmp"];
const DRAWN: usize = 6;

/// Un nom de fichier sans extension, tiré d'un titre. Windows l'accepte toujours, et il se lit comme il est écrit.
///
/// Un signe interdit devient « - ». Un signe invisible, ou qui change le sens d'écriture, s'en va. Un nom que Windows garde pour
/// lui, comme CON, est suivi de « _ ».
pub fn safe_stem(title: &str) -> String {
    let clean: String = title
        .chars()
        .filter(|one| !is_hidden(*one))
        .map(|one| match one {
            one if is_forbidden(one) || one.is_control() => STAND_IN,
            one if one.is_whitespace() => ' ',
            one => one,
        })
        .collect();
    let mut stem = trimmed(&clean).to_owned();
    if let Some(end) = reserved(&stem) {
        stem.insert(end, '_');
    }
    let cut: String = stem.chars().take(MAX_STEM).collect();
    // La coupe peut finir sur un espace.
    let stem = trimmed(&cut);
    if stem.is_empty() {
        UNTITLED.to_owned()
    } else {
        stem.to_owned()
    }
}

/// Vrai si Windows garde ce nom tel quel. Sinon, il écrirait sous un autre nom (« Réseau. » devient « Réseau »), dans un flux caché
/// (« a:b ») ou vers un appareil (« NUL »). Un nom de temporaire est refusé aussi : le ménage l'emporterait.
pub(crate) fn is_kept(name: &str) -> bool {
    let forbidden = |one: char| is_forbidden(one) || one.is_control();
    !name.is_empty()
        && !name.contains(forbidden)
        && !name.ends_with([' ', '.'])
        && reserved(name).is_none()
        && !is_temporary(name)
}

fn is_forbidden(one: char) -> bool {
    matches!(one, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// Windows retire de lui-même un point ou un espace final : le fichier aurait un autre nom que celui demandé.
fn trimmed(name: &str) -> &str {
    name.trim_start().trim_end_matches([' ', '.'])
}

/// Vrai pour un signe qui ne se voit pas : deux noms différents seraient pareils à l'œil, ou se liraient à l'envers.
fn is_hidden(one: char) -> bool {
    matches!(one, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
        | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fff8}' | '\u{1bca0}'..='\u{1bca3}'
        | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Si Windows garde ce nom pour un appareil, la place où il finit. L'extension n'y change rien : « CON.réseau » en est un.
fn reserved(stem: &str) -> Option<usize> {
    let device = stem.split('.').next().unwrap_or_default().trim_end();
    let upper = device.to_uppercase();
    let numbered = |port: &str| {
        let number = upper.strip_prefix(port)?;
        let mut digits = number.chars();
        let digit = digits.next()?;
        (digits.next().is_none() && matches!(digit, '0'..='9' | '¹' | '²' | '³')).then_some(())
    };
    let taken = matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered("COM").is_some()
        || numbered("LPT").is_some();
    taken.then_some(device.len())
}

/// Un nom de temporaire, tiré au hasard : `.ecriture-k3x90a.tmp`.
pub(crate) fn temporary() -> String {
    let [start, end] = TEMPORARY;
    format!("{start}{}{end}", drawn(DRAWN))
}

/// Vrai si ce nom est exactement celui d'un de nos temporaires. Ceux de kyfRev, écrits avec des majuscules, comptent aussi.
pub(crate) fn is_temporary(name: &str) -> bool {
    let [start, end] = TEMPORARY;
    let middle = name.strip_prefix(start).and_then(|rest| rest.strip_suffix(end));
    middle
        .is_some_and(|middle| middle.len() == DRAWN && middle.bytes().all(|one| one.is_ascii_alphanumeric()))
}

/// Des chiffres en base 36, tirés au hasard. Treize au plus portent 64 bits.
pub(crate) fn drawn(length: usize) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut rest = RandomState::new().build_hasher().finish();
    (0..length)
        .map(|_| {
            let digit = DIGITS[(rest % 36) as usize];
            rest /= 36;
            char::from(digit)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les règles de Windows, écrites à part : elles jugent le résultat, sans rien partager avec lui.
    fn is_valid(name: &str) -> bool {
        let length = name.encode_utf16().count();
        let device = name.split('.').next().unwrap().trim_end().to_uppercase();
        let devices = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
        let port = |start: &str| {
            let number = device
                .strip_prefix(start)
                .map(|rest| rest.chars().collect::<Vec<_>>());
            matches!(number.as_deref(), Some(['0'..='9' | '¹' | '²' | '³']))
        };
        (1..=255).contains(&length)
            && !name
                .chars()
                .any(|one| "<>:\"/\\|?*".contains(one) || one.is_control())
            && !name
                .chars()
                .any(|one| ('\u{202a}'..='\u{202e}').contains(&one) || one == '\u{200f}')
            && !name.ends_with([' ', '.'])
            && !name.starts_with(' ')
            && !devices.contains(&device.as_str())
            && !port("COM")
            && !port("LPT")
    }

    #[test]
    fn table_des_noms() {
        let long = "é".repeat(300);
        let cut = "é".repeat(120);
        for (title, expected) in [
            ("Petit bureau", "Petit bureau"),
            ("a:b", "a-b"),
            ("Site <1> \"A\" | B/C\\D?*", "Site -1- -A- - B-C-D--"),
            ("CON", "CON_"),
            ("con", "con_"),
            ("CON.réseau", "CON_.réseau"),
            ("NUL .txt", "NUL_ .txt"),
            ("COM1", "COM1_"),
            ("LPT²", "LPT²_"),
            ("COM10", "COM10"),
            ("CONSEIL", "CONSEIL"),
            ("Réseau.", "Réseau"),
            ("Réseau . . ", "Réseau"),
            ("  Réseau", "Réseau"),
            // Se lirait « Schémaexe.png ».
            ("Schéma\u{202e}gnp.exe", "Schémagnp.exe"),
            ("C\u{200b}ON", "CON_"),
            ("deux\nlignes", "deux-lignes"),
            ("\t", "-"),
            ("", "Schéma"),
            (" . ", "Schéma"),
            ("\u{202e}", "Schéma"),
            (&long, &cut),
        ] {
            assert_eq!(safe_stem(title), expected, "{title:?}");
        }
    }

    /// Mille tirages parmi ce qui dérange, à graine fixe : toujours un nom valide, et le rendre sûr deux fois n'y change rien.
    #[test]
    fn tout_titre_donne_un_nom_valide() {
        let pieces = [
            "CON", "nul", "COM", "LPT", "1", "³", ".", " ", ":", "/", "*", "\0", "\u{202e}", "\u{200d}", "é",
            "网", "👩", "a", "_", "\u{a0}", "\u{3000}", "ı", "ﬀ",
        ];
        let mut seed = 7u64;
        for _ in 0..20_000 {
            let mut title = String::new();
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            for turn in 0..(seed >> 60) * if seed >> 59 & 1 == 1 { 1 } else { 20 } {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(turn | 1);
                title.push_str(pieces[(seed >> 33) as usize % pieces.len()]);
            }
            let stem = safe_stem(&title);
            assert!(is_valid(&stem), "{title:?} donne {stem:?}");
            assert!(is_valid(&format!("{stem} (2).kyftopo")), "{stem:?}");
            assert_eq!(safe_stem(&stem), stem);
            assert!(is_kept(&format!("{stem}.kyftopo")), "{stem:?}");
        }
    }

    #[test]
    fn un_temporaire_se_reconnait_exactement() {
        assert!(is_temporary(&temporary()));
        assert!(is_temporary(".ecriture-aB3xYz.tmp"));
        for other in [
            ".ecriture-.tmp",
            ".ecriture-abcde.tmp",
            ".ecriture-abcdefg.tmp",
            ".ecriture-abc de.tmp",
            ".ecriture-abcdéf.tmp",
            ".ecriture-abcdef.tmp.kyftopo",
            "x.ecriture-abcdef.tmp",
            ".Ecriture-abcdef.tmp",
        ] {
            assert!(!is_temporary(other), "{other}");
        }
    }
}
