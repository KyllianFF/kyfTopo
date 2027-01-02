//! Les textes : ce que l'on en garde, et comment ils se cherchent.

use crate::MAX_NOTE;

/// Vrai pour ce qui sépare deux mots : un blanc, une fin de ligne, un caractère de contrôle, ou l'espace sans largeur.
fn is_blank(one: char) -> bool {
    one.is_whitespace() || one.is_control() || matches!(one, '\u{61c}' | '\u{200b}' | '\u{feff}')
}

/// Vrai pour un signe qui ne se voit pas, ou qui ne montre qu'un vide : deux noms différents seraient pareils à l'œil. Ceux qui changent
/// le sens d'écriture feraient en plus lire un nom à l'envers.
fn is_hidden(one: char) -> bool {
    matches!(one, '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{ffa0}' | '\u{fff0}'..='\u{fff8}'
        | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Vrai pour un signe dessiné qui peut être un emoji.
fn is_emoji(one: char) -> bool {
    matches!(one, '\u{a9}' | '\u{ae}' | '\u{203c}' | '\u{2049}' | '\u{2122}' | '\u{2139}'
        | '\u{2194}'..='\u{21aa}' | '\u{231a}'..='\u{23ff}' | '\u{24c2}' | '\u{25aa}'..='\u{25fe}'
        | '\u{2600}'..='\u{27bf}' | '\u{2934}' | '\u{2935}' | '\u{2b05}'..='\u{2b55}'
        | '\u{3030}' | '\u{303d}' | '\u{3297}' | '\u{3299}' | '\u{1f000}'..='\u{1faff}')
}

const EMOJI_STYLE: char = '\u{fe0f}';
const JOINER: char = '\u{200d}';
const KEYCAP: char = '\u{20e3}';

/// Vrai si ce signe caché tient un emoji ensemble : sans lui, une famille deviendrait trois personnes.
fn holds_emoji(before: Option<char>, one: char, after: Option<char>) -> bool {
    let Some(before) = before else { return false };
    match one {
        EMOJI_STYLE => is_emoji(before) || (after == Some(KEYCAP) && matches!(before, '0'..='9' | '#' | '*')),
        JOINER => (is_emoji(before) || before == EMOJI_STYLE) && after.is_some_and(is_emoji),
        _ => false,
    }
}

/// Chaque accent, puis les lettres qui le portent : sans lui, avec lui. De À à ž, plus ș et ț : les langues d'Europe
/// écrites en lettres latines.
const ACCENTS: [(char, &str); 14] = [
    ('\u{300}', "AÀEÈIÌOÒUÙaàeèiìoòuù"),
    ('\u{301}', "AÁEÉIÍOÓUÚYÝaáeéiíoóuúyýCĆcćLĹlĺNŃnńRŔrŕSŚsśZŹzź"),
    ('\u{302}', "AÂEÊIÎOÔUÛaâeêiîoôuûCĈcĉGĜgĝHĤhĥJĴjĵSŜsŝWŴwŵYŶyŷ"),
    ('\u{303}', "AÃNÑOÕaãnñoõIĨiĩUŨuũ"),
    ('\u{304}', "AĀaāEĒeēIĪiīOŌoōUŪuū"),
    ('\u{306}', "AĂaăEĔeĕGĞgğIĬiĭOŎoŏUŬuŭ"),
    ('\u{307}', "CĊcċEĖeėGĠgġIİZŻzż"),
    ('\u{308}', "AÄEËIÏOÖUÜaäeëiïoöuüyÿYŸ"),
    ('\u{30a}', "AÅaåUŮuů"),
    ('\u{30b}', "OŐoőUŰuű"),
    ('\u{30c}', "CČcčDĎdďEĚeěLĽlľNŇnňRŘrřSŠsšTŤtťZŽzž"),
    ('\u{326}', "SȘsșTȚtț"),
    ('\u{327}', "CÇcçGĢgģKĶkķLĻlļNŅnņRŖrŗSŞsşTŢtţ"),
    ('\u{328}', "AĄaąEĘeęIĮiįUŲuų"),
];

/// La lettre avec son accent, en un seul signe.
fn accented(letter: char, accent: char) -> Option<char> {
    let (_, letters) = ACCENTS.iter().find(|(one, _)| *one == accent)?;
    let mut letters = letters.chars();
    while let (Some(plain), Some(joined)) = (letters.next(), letters.next()) {
        if plain == letter {
            return Some(joined);
        }
    }
    None
}

/// Le texte sur une seule ligne : ce qui sépare deux mots y fait un seul espace, et aucun aux deux bouts. Un signe caché s'en va
/// sans laisser d'espace, sauf dans un emoji, et un accent écrit à part se joint à sa lettre s'il est dans [`ACCENTS`]. Deux textes
/// pareils à l'œil sont donc égaux dans ces langues ; ailleurs, une lettre accentuée peut garder deux écritures.
pub fn one_line(text: &str) -> String {
    shorten(text, usize::MAX).0
}

/// Comme [`one_line`], coupé à `max` caractères. Dit aussi s'il a fallu couper.
pub fn shorten(text: &str, max: usize) -> (String, bool) {
    let mut line = String::new();
    let (mut count, mut space) = (0, false);
    // Le dernier signe écrit.
    let mut last = None;
    let mut signs = text.chars().peekable();
    while let Some(one) = signs.next() {
        let before = last.filter(|_| !space);
        if (is_blank(one) || is_hidden(one)) && !holds_emoji(before, one, signs.peek().copied()) {
            space |= is_blank(one) && last.is_some();
            continue;
        }
        if let Some(joined) = before.and_then(|letter| accented(letter, one)) {
            line.pop();
            line.push(joined);
            last = Some(joined);
            continue;
        }
        count += 1 + usize::from(space);
        if count > max {
            // La coupe peut tomber au milieu d'un emoji : le signe qui en tenait la suite part aussi.
            let half = line.strip_suffix(JOINER);
            let half = half.or_else(|| {
                line.strip_suffix(EMOJI_STYLE)
                    .filter(|line| !line.ends_with(is_emoji))
            });
            line.truncate(half.unwrap_or(&line).len());
            return (line, true);
        }
        if std::mem::take(&mut space) {
            line.push(' ');
        }
        line.push(one);
        last = Some(one);
    }
    (line, false)
}

/// Une colonne plus large que cela n'aligne plus les suivantes.
const WIDEST_COLUMN: usize = 40;
/// Un grand tableau serre ses colonnes, plutôt que de ne plus tenir dans une note.
const NARROWER: [usize; 4] = [WIDEST_COLUMN, 24, 12, 0];

/// Un texte de plusieurs lignes, tel qu'il se lit sur le plan : sans signe caché ni changement du sens d'écriture, les espaces gardés, et
/// les tabulations changées en espaces qui alignent leurs colonnes. Ni ligne blanche au début, ni à la fin. Le nettoyer deux fois ne
/// change rien.
pub fn many_lines(text: &str) -> String {
    let lines = shown(text, MAX_NOTE);
    let lines: Vec<&str> = lines.iter().map(|line| line.trim_end()).collect();
    let first = lines.iter().take_while(|line| line.is_empty()).count();
    let last = lines.iter().rposition(|line| !line.is_empty());
    let kept = last.and_then(|last| lines.get(first..=last));
    kept.unwrap_or_default().join("\n")
}

/// Ce que l'on colle dans un texte de plusieurs lignes, tel que [`many_lines`] le gardera : ce qui se compte est ce qui se garde. `most` :
/// la place qu'il y a. Un tableau s'y serre ; un texte trop long reste trop long. Les lignes blanches des deux bouts restent.
pub fn pasted(text: &str, most: usize) -> String {
    shown(text, most).join("\n")
}

/// Les lignes d'un texte, sans signe caché, ses tabulations changées en espaces.
fn shown(text: &str, most: usize) -> Vec<String> {
    let text = text
        .replace("\r\n", "\n")
        .replace(['\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'], "\n");
    let lines: Vec<String> = text.split('\n').map(visible).collect();
    if !text.contains('\t') {
        return lines;
    }
    let fits = |lines: &Vec<String>| {
        let signs: usize = lines.iter().map(|line| line.chars().count() + 1).sum();
        signs <= most + 1
    };
    let mut all = NARROWER.iter().map(|widest| aligned(&lines, *widest));
    // Une espace par tabulation : jamais plus long que le texte d'origine.
    let least = || {
        let lines = lines.iter().map(|line| line.replace('\t', " "));
        lines.map(|line| line.trim_end().to_owned()).collect()
    };
    all.find(fits).unwrap_or_else(least)
}

/// Une ligne sans signe caché. Ses espaces et ses tabulations restent.
fn visible(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    let mut last = None;
    let mut signs = text.chars().peekable();
    while let Some(one) = signs.next() {
        if let Some(joined) = last.and_then(|letter| accented(letter, one)) {
            line.pop();
            line.push(joined);
            last = Some(joined);
            continue;
        }
        let is_space = one.is_whitespace();
        if !is_space && (is_blank(one) || is_hidden(one)) && !holds_emoji(last, one, signs.peek().copied()) {
            continue;
        }
        let one = match one {
            // Une espace insécable, ou fine, reste telle quelle : l'écriture française en a besoin.
            '\t' | '\u{a0}' | '\u{2009}' | '\u{202f}' => one,
            _ if is_space => ' ',
            _ => one,
        };
        line.push(one);
        last = Some(one);
    }
    line
}

/// Chaque colonne à la largeur de son texte le plus long, `widest` au plus, et deux espaces entre deux colonnes.
fn aligned(lines: &[String], widest: usize) -> Vec<String> {
    let mut widths: Vec<usize> = Vec::new();
    for line in lines {
        let cells: Vec<&str> = line.split('\t').collect();
        // La dernière ne pousse rien.
        let pushing = cells.len().saturating_sub(1);
        for (rank, cell) in cells.iter().take(pushing).enumerate() {
            let width = cell.trim_end().chars().count().min(widest);
            match widths.get_mut(rank) {
                Some(own) => *own = width.max(*own),
                None => widths.push(width),
            }
        }
    }
    let line = |line: &String| {
        let mut out = String::with_capacity(line.len());
        let mut cells = line.split('\t').enumerate().peekable();
        while let Some((rank, cell)) = cells.next() {
            if cells.peek().is_none() {
                out.push_str(cell);
                break;
            }
            let cell = cell.trim_end();
            out.push_str(cell);
            let width = widths.get(rank).copied().unwrap_or_default();
            let gap = width.saturating_sub(cell.chars().count()) + 2;
            out.extend(std::iter::repeat_n(' ', gap));
        }
        out.truncate(out.trim_end().len());
        out
    };
    lines.iter().map(line).collect()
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
            ("SW\u{2028}Core\u{2029}2", "SW Core 2"),
            ("SW\u{200e}-Core", "SW-Core"),
            ("Bucures\u{326}ti, T\u{326}", "București, Ț"),
            ("\u{0}\u{7f}\u{feff}", ""),
            ("", ""),
        ] {
            assert_eq!(one_line(text), line);
        }
    }

    /// Des signes sans largeur, ou qui ne montrent qu'un vide.
    #[test]
    fn un_signe_invisible_ne_reste_pas() {
        for sign in [
            '\u{ad}',
            '\u{34f}',
            '\u{115f}',
            '\u{1160}',
            '\u{180e}',
            '\u{206e}',
            '\u{2800}',
            '\u{3164}',
            '\u{fe00}',
            '\u{fe0f}',
            '\u{ffa0}',
            '\u{e0041}',
            '\u{e01ef}',
        ]
        .into_iter()
        .chain('\u{200c}'..='\u{200f}')
        .chain('\u{202a}'..='\u{202e}')
        .chain('\u{2060}'..='\u{2069}')
        {
            let code = sign.escape_unicode();
            assert_eq!(one_line(&format!("{sign} {sign}{sign}")), "", "{code}");
            assert_eq!(
                one_line(&format!("{sign}SW{sign} {sign}Co{sign}{sign}re{sign}")),
                "SW Core",
                "{code}"
            );
        }
    }

    #[test]
    fn un_emoji_compose_reste_entier() {
        for emoji in [
            "👨\u{200d}👩\u{200d}👧",
            "👩🏽\u{200d}💻",
            "❤\u{fe0f}\u{200d}🔥",
            "🏳\u{fe0f}\u{200d}🌈",
            "☁\u{fe0f}",
            "1\u{fe0f}\u{20e3}",
            "🇫🇷",
        ] {
            let name = format!("Salle {emoji} 2");
            assert_eq!(one_line(&name), name);
        }
        // Hors d'un emoji, les mêmes signes ne servent à rien.
        for (text, line) in [
            ("SW1\u{fe0f}", "SW1"),
            ("1\u{fe0f}2", "12"),
            ("☁\u{fe0f}\u{fe0f}", "☁\u{fe0f}"),
            ("👨 \u{fe0f}x", "👨 x"),
            ("👨\u{200d}", "👨"),
            ("👨\u{200d}x", "👨x"),
            ("a\u{200d}b", "ab"),
            ("\u{200d}👨", "👨"),
        ] {
            assert_eq!(one_line(text), line, "{}", text.escape_unicode());
        }
    }

    /// Nettoyer deux fois ne change plus rien, quel que soit l'ordre des signes : un nom gardé est toujours égal à lui-même.
    #[test]
    fn un_texte_propre_le_reste() {
        let signs = [
            'e', ' ', '1', '\u{301}', '\u{200d}', '\u{fe0f}', '\u{ad}', '\u{20e3}', '👨',
        ];
        for mut rank in 0..signs.len().pow(6) {
            let mut text = String::new();
            for _ in 0..6 {
                text.push(signs[rank % signs.len()]);
                rank /= signs.len();
            }
            let line = one_line(&text);
            assert_eq!(one_line(&line), line, "{}", text.escape_unicode());
            assert!(!line.contains("  ") && line.trim() == line);
            assert_eq!(shorten(&line, line.chars().count()), (line, false));
            let (cut, _) = shorten(&text, 3);
            assert!(cut.chars().count() <= 3);
            assert_eq!(one_line(&cut), cut, "{}", text.escape_unicode());
        }
    }

    /// Un accent écrit à part se joint à sa lettre : deux noms pareils à l'œil sont alors égaux.
    #[test]
    fn un_accent_se_joint_a_sa_lettre() {
        assert_eq!(one_line("Re\u{301}seau de\u{301}porte\u{301}"), "Réseau déporté");
        assert_eq!(one_line("C\u{327}a, u\u{30a}, o\u{30b}, n\u{303}"), "Ça, ů, ő, ñ");
        // Une lettre sans forme jointe, ou un accent seul, restent.
        for text in ["x\u{301}", "\u{301}", "e \u{301}"] {
            assert_eq!(one_line(text), text);
        }
    }

    #[test]
    fn un_texte_de_plusieurs_lignes_garde_ses_espaces_et_aligne_ses_colonnes() {
        for (text, kept) in [
            (
                "10.0.10.0/24  SW-Core\n0.0.0.0/0     10.0.99.2",
                "10.0.10.0/24  SW-Core\n0.0.0.0/0     10.0.99.2",
            ),
            (
                "10.0.10.0/24\tSW-Core\tGi1/0/1\r\n0.0.0.0/0\t10.0.99.2\tGi1",
                "10.0.10.0/24  SW-Core    Gi1/0/1\n0.0.0.0/0     10.0.99.2  Gi1",
            ),
            ("\n \n  a\u{202e}b \n\n c\r\n\u{2067}\n", "  ab\n\n c"),
            ("Attention\u{a0}: 1\u{202f}000", "Attention\u{a0}: 1\u{202f}000"),
            ("e\u{301}te\u{301} 👨\u{200d}👩", "été 👨\u{200d}👩"),
            (" \t\n\u{200b}", ""),
        ] {
            assert_eq!(many_lines(text), kept, "{}", text.escape_unicode());
            assert_eq!(many_lines(kept), kept, "{}", text.escape_unicode());
        }
    }

    /// Un tableau collé ne grossit pas au point de ne plus tenir : ses colonnes se serrent, puis ne s'alignent plus.
    #[test]
    fn un_tableau_aligne_tient_des_que_son_texte_tient() {
        let head = "10.0.0.0/8\tSW-Coeur-Principal-Batiment-A-Etage-2\tGi1\n";
        for (rows, row) in [
            (300, "1\t2\t3\n"),
            (640, "1\t2\t3\n"),
            (980, "1\t2\n"),
            (3_900, "\t"),
        ] {
            let table = head.to_owned() + &row.repeat(rows);
            let (raw, kept) = (table.chars().count(), many_lines(&table));
            assert!(raw <= MAX_NOTE, "{raw}");
            assert!(
                kept.chars().count() <= MAX_NOTE,
                "{raw} -> {}",
                kept.chars().count()
            );
            assert!(!kept.contains('\t') && many_lines(&kept) == kept);
            // Ce qui se colle est ce qui se garde.
            assert_eq!(many_lines(&pasted(&table, MAX_NOTE)), kept);
            let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
            assert_eq!(words(&kept), words(&table));
        }
        assert_eq!(pasted("a\tb\r\n\u{202e}cc\td\n", 100), "a   b\ncc  d\n");
        assert_eq!(pasted("a\tb\ncc\td", 9), "a b\ncc d");
    }

    #[test]
    fn un_texte_se_cherche_sans_casse_ni_accents() {
        assert_eq!(fold("Répartiteur de CŒUR"), "repartiteur de coeur");
        assert_eq!(fold("e\u{301}te\u{301}"), "ete");
    }
}
