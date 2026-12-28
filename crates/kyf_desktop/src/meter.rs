//! Les mesures de la fenêtre et l'essai de dix secondes.

use kyf_app::trial::{self, Summary};
use std::collections::VecDeque;

/// Images gardées hors essai.
const KEPT: usize = 600;
/// Au-delà, en secondes, la fenêtre était au repos : ce n'est pas la durée d'une image.
const PAUSE: f64 = 0.25;
/// Écart admis entre deux images, en millisecondes. Un écran à 60 Hz rend une image toutes les 16,7 ms, et
/// l'heure relevée bouge un peu : sans cette marge, un écran parfaitement suivi serait refusé.
pub const TOLERANCE: f64 = 1.0;

/// Les durées d'une série d'images, en millisecondes.
#[derive(Clone, Default)]
struct Series {
    /// Écart entre deux images, attente de l'écran comprise.
    gaps: VecDeque<f64>,
    /// Travail du processeur pour une image.
    work: VecDeque<f64>,
}

impl Series {
    fn result(&self) -> Option<Outcome> {
        Some(Outcome {
            gaps: Summary::new(self.gaps.iter().copied())?,
            work: Summary::new(self.work.iter().copied()).unwrap_or_default(),
        })
    }
}

/// Le résumé d'une série.
#[derive(Clone, Copy)]
pub struct Outcome {
    /// Écart entre deux images.
    pub gaps: Summary,
    /// Travail du processeur.
    pub work: Summary,
}

impl Outcome {
    /// Vrai si l'essai est tenu.
    pub fn holds(&self) -> bool {
        self.gaps.holds(TOLERANCE)
    }
}

struct Trial {
    start: f64,
    series: Series,
    view: kyf_scene::View,
}

/// Relève la durée des images.
#[derive(Default)]
pub struct Meter {
    last: Option<f64>,
    recent: Series,
    trial: Option<Trial>,
    /// Le résultat du dernier essai.
    pub outcome: Option<Outcome>,
}

impl Meter {
    /// Note une image commencée à `now` secondes. `work` : travail de l'image précédente, en secondes.
    pub fn frame(&mut self, now: f64, work: Option<f32>) {
        let gap = self.last.replace(now).map(|last| now - last);
        let Some(gap) = gap else {
            return;
        };
        let series = match &mut self.trial {
            Some(trial) => &mut trial.series,
            None if gap < PAUSE => &mut self.recent,
            None => return,
        };
        series.gaps.push_back(gap * 1000.0);
        if let Some(work) = work {
            series.work.push_back(f64::from(work) * 1000.0);
        }
        if self.trial.is_none() {
            for values in [&mut self.recent.gaps, &mut self.recent.work] {
                while values.len() > KEPT {
                    values.pop_front();
                }
            }
        }
    }

    /// Le résumé des dernières images en mouvement.
    pub fn recent(&self) -> Option<Outcome> {
        self.recent.result()
    }

    /// Lance l'essai. `view` sera rendue à la fin.
    pub fn start(&mut self, now: f64, view: kyf_scene::View) {
        self.outcome = None;
        self.trial = Some(Trial {
            start: now,
            series: Series::default(),
            view,
        });
    }

    /// Vrai si un essai est en cours.
    pub fn running(&self) -> bool {
        self.trial.is_some()
    }

    /// Avancement de l'essai, de 0 à 1.
    pub fn progress(&self, now: f64) -> Option<f64> {
        self.trial
            .as_ref()
            .map(|trial| ((now - trial.start) / trial::DURATION).clamp(0.0, 1.0))
    }

    /// Finit l'essai et rend la vue d'avant. `keep` : garder le résultat ; faux s'il est interrompu.
    pub fn stop(&mut self, keep: bool) -> Option<kyf_scene::View> {
        let trial = self.trial.take()?;
        self.outcome = trial.series.result().filter(|_| keep);
        Some(trial.view)
    }
}

/// Un nombre à la française, avec une décimale.
pub fn decimal(value: f64) -> String {
    format!("{value:.1}").replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_repos_ne_compte_pas_mais_un_blocage_pendant_l_essai_compte() {
        let mut meter = Meter::default();
        for now in [0.0, 0.010, 0.020, 5.0, 5.010] {
            meter.frame(now, Some(0.002));
        }
        let recent = meter.recent().unwrap();
        assert_eq!(recent.gaps.count, 3);
        assert!(recent.gaps.worst < 11.0);

        meter.start(5.010, kyf_scene::View::default());
        meter.frame(5.020, None);
        meter.frame(6.020, None);
        assert!((meter.progress(6.010).unwrap() - 0.1).abs() < 1e-9);
        assert!(meter.stop(true).is_some());
        let outcome = meter.outcome.unwrap();
        assert!((outcome.gaps.worst - 1000.0).abs() < 1e-6 && !outcome.holds());
        assert!(meter.stop(true).is_none());
    }

    #[test]
    fn un_essai_interrompu_ne_donne_pas_de_resultat() {
        let mut meter = Meter::default();
        meter.start(0.0, kyf_scene::View::default());
        meter.frame(0.0, None);
        meter.frame(0.01, None);
        meter.stop(false);
        assert!(meter.outcome.is_none());
    }

    #[test]
    fn les_nombres_s_ecrivent_avec_une_virgule() {
        assert_eq!(decimal(16.64), "16,6");
    }
}
