//! Chercher un mot au milieu de beaucoup d'autres sans les relire tous.

/// Des textes, et toutes les fins de chacun, rangées : un mot pris dans l'un d'eux commence l'une d'elles.
#[derive(Default)]
pub(super) struct Inside {
    signs: Vec<char>,
    /// Où commence chaque fin, et où s'arrête son texte.
    tails: Vec<(usize, usize)>,
}

impl Inside {
    /// Seules comptent les fins où peut commencer un mot de [`super::LONG`] lettres.
    pub(super) fn new(texts: impl IntoIterator<Item = String>) -> Self {
        let (mut signs, mut tails) = (Vec::new(), Vec::new());
        for text in texts {
            let from = signs.len();
            signs.extend(text.chars());
            let end = signs.len();
            let mut run = 0;
            for at in (from..end).rev() {
                run = if signs[at].is_alphabetic() { run + 1 } else { 0 };
                if run >= super::LONG {
                    tails.push((at, end));
                }
            }
        }
        tails.sort_unstable_by(|one, other| signs[one.0..one.1].cmp(&signs[other.0..other.1]));
        Self { signs, tails }
    }

    /// Vrai si l'un des textes contient ce mot.
    pub(super) fn holds(&self, word: &[char]) -> bool {
        let tail = |(from, end): &(usize, usize)| &self.signs[*from..*end];
        let at = self.tails.partition_point(|own| tail(own) < word);
        self.tails.get(at).is_some_and(|own| tail(own).starts_with(word))
    }
}
