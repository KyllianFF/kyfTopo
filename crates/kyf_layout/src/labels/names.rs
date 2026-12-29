//! Les noms d'interfaces, écrits court : `G1/0/1–4`, et les débits : `2,5G`.

use kyf_model::Speed;
use std::collections::HashMap;

/// Le nombre à la fin d'un nom, tel qu'il est écrit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Number<'a> {
    value: u64,
    /// Ses chiffres, zéros de tête compris.
    digits: &'a str,
}

impl Number<'_> {
    /// Vrai si `next` s'écrit juste après : 9 puis 10, 09 puis 10, mais pas 1 puis 02.
    fn is_before(&self, next: &Self) -> bool {
        let width = next.value.checked_ilog10().unwrap_or(0) as usize + 1;
        self.value.checked_add(1) == Some(next.value) && next.digits.len() == width.max(self.digits.len())
    }
}

/// Ce qui précède le dernier nombre d'un nom, et ce nombre. Trop long pour être compté, il fait partie du nom.
fn split(name: &str) -> (&str, Option<Number<'_>>) {
    let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &name[prefix.len()..];
    match digits.parse() {
        Ok(value) => (prefix, Some(Number { value, digits })),
        Err(_) => (name, None),
    }
}

/// Des noms écrits en plages : `G1/0/1` à `G1/0/4` donnent `G1/0/1–4`. Les noms de même début se suivent, dans l'ordre
/// où ce début apparaît ; leurs nombres sont triés, et chacun n'est écrit qu'une fois.
pub fn ranges<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let mut ranks: HashMap<(&str, bool), usize> = HashMap::new();
    let mut families: Vec<(&str, Vec<Number>)> = Vec::new();
    for name in names {
        let (prefix, number) = split(name);
        let rank = *ranks.entry((prefix, number.is_some())).or_insert_with(|| {
            families.push((prefix, Vec::new()));
            families.len() - 1
        });
        families[rank].1.extend(number);
    }
    let mut text = String::new();
    for (rank, (prefix, mut numbers)) in families.into_iter().enumerate() {
        if rank > 0 {
            text.push_str(", ");
        }
        text.push_str(prefix);
        numbers.sort_unstable();
        numbers.dedup();
        for (rank, run) in numbers.chunk_by(Number::is_before).enumerate() {
            if rank > 0 {
                text.push(',');
            }
            if let [first, .., last] = run {
                text.extend([first.digits, "–", last.digits]);
            } else {
                text.extend(run.iter().map(|number| number.digits));
            }
        }
    }
    text
}

/// Le sens d'une suite de noms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
}

/// Le sens de noms qui se suivent sans trou, dans l'ordre donné. `None` s'ils ne se suivent pas, ou s'il n'y en a qu'un.
pub fn way(names: &[&str]) -> Option<Way> {
    let (prefix, _) = split(names.first()?);
    let numbers: Option<Vec<Number>> = names
        .iter()
        .map(|name| split(name))
        .map(|(own, number)| number.filter(|_| own == prefix))
        .collect();
    let numbers = numbers.filter(|numbers| numbers.len() > 1)?;
    let mut pairs = numbers.windows(2);
    if pairs.clone().all(|pair| pair[0].is_before(&pair[1])) {
        Some(Way::Up)
    } else {
        pairs.all(|pair| pair[1].is_before(&pair[0])).then_some(Way::Down)
    }
}

/// Un débit en court : `100M`, `2,5G`, `10G`.
pub fn speed(speed: Speed) -> String {
    let mbits = speed.mbits();
    if mbits < 1_000 {
        return format!("{mbits}M");
    }
    let tenths = (mbits + 50) / 100;
    let (units, rest) = (tenths / 10, tenths % 10);
    // Une espace fine sépare les milliers. Celle de kyfRev (U+202F) manque à la police livrée.
    let mut text = match units / 1_000 {
        0 => units.to_string(),
        thousands => format!("{thousands}\u{2009}{:03}", units % 1_000),
    };
    if rest > 0 {
        text.push_str(&format!(",{rest}"));
    }
    text + "G"
}

/// Un texte ramené à `max` caractères, points de suspension compris. Le second résultat dit s'il a été coupé.
pub fn cut(text: String, max: usize) -> (String, bool) {
    if text.chars().nth(max).is_none() {
        return (text, false);
    }
    (text.chars().take(max - 1).chain(['…']).collect(), true)
}

/// Comme [`cut`], mais après un numéro entier : `Trunk · U 1 · T 10,20,…`.
pub fn cut_list(text: String, max: usize) -> (String, bool) {
    let (mut text, was_cut) = cut(text, max);
    if was_cut && let Some(comma) = text.rfind(',') {
        text.truncate(comma + 1);
        text.push('…');
    }
    (text, was_cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn des_noms_qui_se_suivent_font_une_plage() {
        let cases: [(&[&str], &str); 13] = [
            (&[], ""),
            (&["G1/0/1"], "G1/0/1"),
            (&["G1/0/1", "G1/0/2", "G1/0/3", "G1/0/4"], "G1/0/1–4"),
            // Dans le désordre, avec un trou et un double.
            (&["G1/0/5", "G1/0/2", "G1/0/1", "G1/0/2"], "G1/0/1–2,5"),
            (&["G1/0/9", "G1/0/10"], "G1/0/9–10"),
            // Deux membres d'une pile.
            (&["G1/0/1", "G2/0/1", "G1/0/2"], "G1/0/1–2, G2/0/1"),
            (&["WAN", "LAN", "WAN"], "WAN, LAN"),
            (&["LAN", "LAN1", "LAN2"], "LAN, LAN1–2"),
            (&["1", "2"], "1–2"),
            // Les zéros de tête restent.
            (&["eth08", "eth09", "eth10", "eth11"], "eth08–11"),
            (&["eth1", "eth02"], "eth1,02"),
            (&["Étage-1", "Étage-2"], "Étage-1–2"),
            // Un nombre démesuré n'en est pas un.
            (
                &["a99999999999999999999999", "a18446744073709551615"],
                "a99999999999999999999999, a18446744073709551615",
            ),
        ];
        for (names, expected) in cases {
            assert_eq!(ranges(names.iter().copied()), expected);
        }
    }

    #[test]
    fn une_suite_a_un_sens() {
        for (names, expected) in [
            (&["1/1", "1/2", "1/3"][..], Some(Way::Up)),
            (&["1/3", "1/2", "1/1"], Some(Way::Down)),
            (&["1/10", "1/9"], Some(Way::Down)),
            (&["01", "02"], Some(Way::Up)),
            (&["1/1", "1/3"], None),
            (&["1/1", "1/2", "1/1"], None),
            (&["1/1", "1/1"], None),
            (&["1/1", "2/2"], None),
            (&["WAN", "LAN"], None),
            (&["1/1"], None),
            (&[], None),
        ] {
            assert_eq!(way(names), expected, "{names:?}");
        }
    }

    #[test]
    fn un_debit_s_ecrit_court() {
        // Relevés avec `toLocaleString("fr-FR")` de Node 26, à l'espace près.
        for (mbits, expected) in [
            (1, "1M"),
            (100, "100M"),
            (999, "999M"),
            (1_000, "1G"),
            (1_049, "1G"),
            (1_050, "1,1G"),
            (1_150, "1,2G"),
            (2_500, "2,5G"),
            (9_950, "10G"),
            (100_000, "100G"),
            (1_000_000, "1\u{2009}000G"),
            (10_000_000, "10\u{2009}000G"),
        ] {
            assert_eq!(speed(Speed::from_mbits(mbits).unwrap()), expected);
        }
    }

    #[test]
    fn une_liste_se_coupe_apres_un_numero_entier() {
        let text = |text: &str| cut_list(text.to_owned(), 32);
        assert_eq!(
            text("Trunk · T 10,20,30"),
            ("Trunk · T 10,20,30".to_owned(), false)
        );
        let exact = "Trunk · U 1 · T 10,20,30,40,5000";
        assert_eq!(exact.chars().count(), 32);
        assert_eq!(text(exact), (exact.to_owned(), false));
        let (short, was_cut) = text("Trunk · U 1 · T 10,20,30-40,50-60,70");
        assert_eq!((short.as_str(), was_cut), ("Trunk · U 1 · T 10,20,30-40,…", true));
        assert_eq!(cut("é".repeat(30), 28).0.chars().count(), 28);
    }
}
