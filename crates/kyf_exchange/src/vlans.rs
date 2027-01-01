//! Les numéros de VLAN dont se sert une page.

use kyf_model::VlanId;

/// Un de plus que le plus grand numéro, arrondi au mot.
const WORDS: usize = (VlanId::MAX as usize + 1).div_ceil(64);

/// Des numéros de VLAN : un bit pour chacun. Vingt mille équipements sur deux cents pages se réunissent ainsi sans rien allouer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbers([u64; WORDS]);

impl Default for Numbers {
    fn default() -> Self {
        Self([0; WORDS])
    }
}

impl Numbers {
    /// Vrai si ce numéro en est.
    pub fn has(&self, number: VlanId) -> bool {
        let at = usize::from(number.number());
        self.0
            .get(at / 64)
            .is_some_and(|word| word & (1 << (at % 64)) != 0)
    }

    /// Ajoute ceux d'une autre liste.
    pub fn join(&mut self, other: &Self) {
        for (own, word) in self.0.iter_mut().zip(other.0) {
            *own |= word;
        }
    }

    /// Ajoute ceux d'un texte, comme `10, 20-30`. Ce qui n'est pas un numéro se passe : un texte que l'on ne sait pas lire en entier en
    /// nomme quand même.
    pub(crate) fn read(&mut self, text: &str) {
        for part in text.split(|c: char| !c.is_ascii_digit() && c != '-') {
            let mut ends = part.split('-').filter_map(|end| end.parse::<usize>().ok());
            if let Some(first) = ends.next() {
                self.range(first, ends.next_back().unwrap_or(first));
            }
        }
    }

    /// Ajoute un numéro, s'il en est un.
    pub(crate) fn number(&mut self, value: f64) {
        if value.fract() == 0.0 && (1.0..=f64::from(VlanId::MAX)).contains(&value) {
            self.range(value as usize, value as usize);
        }
    }

    /// Mot par mot : une liste peut avoir beaucoup de grandes plages.
    fn range(&mut self, first: usize, last: usize) {
        for (at, word) in self.0.iter_mut().enumerate() {
            let (low, high) = (first.max(at * 64), last.min(at * 64 + 63));
            if low <= high {
                *word |= (u64::MAX >> (63 - (high - low))) << (low - at * 64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_numero_d_un_texte_compte() {
        for (text, wanted) in [
            ("", &[][..]),
            ("20", &[20]),
            ("1, 63-65 4094", &[1, 63, 64, 65, 4094]),
            ("dix; 20;;30-", &[20, 30]),
            ("40-38", &[]),
            ("4095 99999999999999999999999 7", &[7]),
            ("-5", &[5]),
        ] {
            let mut numbers = Numbers::default();
            numbers.read(text);
            let found: Vec<u16> = (1..=VlanId::MAX)
                .filter(|number| numbers.has(VlanId::new(*number).unwrap()))
                .collect();
            assert_eq!(found, wanted, "{text}");
        }
        let mut whole = Numbers::default();
        whole.read("1-99999");
        assert!((1..=VlanId::MAX).all(|number| whole.has(VlanId::new(number).unwrap())));
    }

    #[test]
    fn un_nombre_qui_n_en_est_pas_un_se_passe() {
        let mut numbers = Numbers::default();
        for value in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1.5, 4095.0] {
            numbers.number(value);
        }
        assert_eq!(numbers, Numbers::default());
        numbers.number(12.0);
        assert!(numbers.has(VlanId::new(12).unwrap()));
    }
}
