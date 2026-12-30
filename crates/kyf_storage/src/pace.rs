//! Quand écrire. Aucune horloge ici : l'heure est donnée, donc les essais n'attendent pas.

use std::time::Duration;

/// Sans autre modification pendant ce temps, on écrit.
const QUIET: Duration = Duration::from_secs(2);
/// Quand elles s'enchaînent, on écrit quand même à cette cadence. Une seconde de moins que les dix promises : elle laisse à
/// l'écriture le temps de finir.
const LATEST: Duration = Duration::from_secs(9);

/// Le rythme d'une copie : 2 s après une modification, et jamais plus de 10 s sans écrire quand elles s'enchaînent.
///
/// L'heure est un temps écoulé depuis un moment quelconque, toujours le même. Une seule écriture à la fois : ce qui change pendant
/// qu'elle dure partira avec la suivante.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pace {
    /// La première et la dernière modification qui ne sont dans aucune écriture.
    waiting: Option<(Duration, Duration)>,
    /// Vrai pendant une écriture.
    writing: bool,
    /// Le début de la dernière écriture.
    last: Option<Duration>,
}

impl Pace {
    /// Une modification vient d'être faite.
    pub fn changed(&mut self, now: Duration) {
        let first = self.waiting.map_or(now, |(first, _)| first);
        self.waiting = Some((first, now));
    }

    /// Il n'y a plus rien à écrire : tout a été annulé jusqu'à l'état du fichier.
    pub fn nothing_left(&mut self) {
        self.waiting = None;
    }

    /// L'heure de la prochaine écriture, passée ou non. `None` : rien à écrire, ou une écriture est en cours.
    pub fn next(&self) -> Option<Duration> {
        let (first, latest) = self.waiting.filter(|_| !self.writing)?;
        // Dans une suite sans pause, on compte depuis l'écriture d'avant, pas depuis la modification qui l'a suivie.
        let from = self
            .last
            .filter(|last| first.saturating_sub(*last) < QUIET)
            .unwrap_or(first);
        Some((latest + QUIET).min(from + LATEST))
    }

    /// Une écriture commence, à l'heure ou plus tôt (Ctrl+S). Elle emporte tout ce qui a changé jusqu'ici.
    pub fn started(&mut self, now: Duration) {
        self.waiting = None;
        self.writing = true;
        self.last = Some(now);
    }

    /// Elle a réussi.
    pub fn succeeded(&mut self) {
        self.writing = false;
    }

    /// Elle a échoué : ce qu'elle emportait attend de nouveau, et repart dans 2 s. Compter depuis la première modification
    /// relancerait aussitôt une écriture qui vient d'échouer.
    pub fn failed(&mut self, now: Duration) {
        self.writing = false;
        self.waiting = Some((now, now));
        self.last = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    /// Une horloge simulée : une modification à chaque heure donnée, et une écriture qui dure `lasts`. Rend le début des écritures.
    fn writes(changes: &[u64], lasts: u64, until: u64) -> Vec<u64> {
        let (mut pace, mut found, mut end) = (Pace::default(), Vec::new(), None);
        for now in 0..=until {
            if changes.binary_search(&now).is_ok() {
                pace.changed(ms(now));
            }
            if end == Some(now) {
                pace.succeeded();
                end = None;
            }
            if pace.next().is_some_and(|due| due <= ms(now)) {
                pace.started(ms(now));
                found.push(now);
                end = Some(now + lasts);
            }
        }
        found
    }

    #[test]
    fn une_modification_seule_part_deux_secondes_apres() {
        assert_eq!(writes(&[500], 5, 60_000), [2_500]);
        assert_eq!(writes(&[], 5, 60_000), [0; 0]);
    }

    #[test]
    fn une_pause_courte_ne_fait_qu_une_ecriture() {
        assert_eq!(writes(&[0, 1_000, 2_500], 5, 60_000), [4_500]);
    }

    #[test]
    fn soixante_secondes_sans_arret_ne_depassent_jamais_dix() {
        for (step, lasts) in [(1, 5), (50, 180), (700, 900), (1_900, 5)] {
            let changes: Vec<u64> = (0..=60_000).step_by(step).collect();
            let found = writes(&changes, lasts, 70_000);
            assert!(found[0] + lasts <= 10_000, "première à {}", found[0]);
            for pair in found.windows(2) {
                // Du début d'une écriture à la fin de la suivante : ce qu'un arrêt brutal peut faire perdre.
                assert!(
                    pair[1] + lasts - pair[0] <= 10_000,
                    "tous les {step} ms : {pair:?}"
                );
            }
            // Et la toute dernière modification est écrite.
            assert!(found.last().unwrap() >= changes.last().unwrap());
        }
    }

    #[test]
    fn une_seule_ecriture_a_la_fois() {
        let mut pace = Pace::default();
        pace.changed(ms(0));
        pace.started(ms(2_000));
        pace.changed(ms(2_100));
        assert_eq!(pace.next(), None);
        pace.succeeded();
        assert_eq!(pace.next(), Some(ms(4_100)));
    }

    #[test]
    fn un_echec_repart_deux_secondes_plus_tard() {
        let mut pace = Pace::default();
        pace.changed(ms(0));
        pace.started(ms(2_000));
        pace.failed(ms(3_000));
        assert_eq!(pace.next(), Some(ms(5_000)));
        // Même si l'on continue de dessiner.
        pace.changed(ms(4_900));
        assert_eq!(pace.next(), Some(ms(6_900)));
    }

    #[test]
    fn tout_annuler_n_ecrit_rien() {
        let mut pace = Pace::default();
        pace.changed(ms(0));
        pace.nothing_left();
        assert_eq!(pace.next(), None);
    }
}
