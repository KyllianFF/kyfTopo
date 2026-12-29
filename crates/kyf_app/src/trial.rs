//! L'essai de fluidité : un parcours fixe de la vue, et le jugement des durées relevées.

use crate::session::Session;
use kyf_scene::{MAX_ZOOM, Point, Rect, View};

/// Durée de l'essai, en secondes.
pub const DURATION: f64 = 10.0;
/// 95 % des images doivent tenir dans cette durée, en millisecondes : 60 images par seconde.
pub const LIMIT_95: f64 = 16.6;
/// 99 % des images doivent tenir dans cette durée, en millisecondes.
pub const LIMIT_99: f64 = 33.0;
/// Zoom le plus faible de l'essai.
const FAR: f64 = 0.1;

/// La vue au moment `progress` de l'essai, de 0 à 1 : deux allers-retours de 10 à 400 %, en se déplaçant.
pub fn view_at(session: &Session, progress: f64, width: f64, height: f64) -> View {
    let turn = progress.clamp(0.0, 1.0) * std::f64::consts::TAU;
    let depth = (1.0 - (2.0 * turn).cos()) / 2.0;
    let zoom = FAR * (MAX_ZOOM / FAR).powf(depth);
    let bounds = session
        .scene()
        .bounds()
        .unwrap_or(Rect::from_points(Point::default(), Point::default()));
    let center = bounds.center();
    let eye = Point::new(
        center.x + bounds.width() * 0.4 * (3.0 * turn).sin(),
        center.y + bounds.height() * 0.4 * (2.0 * turn).sin(),
    );
    View {
        zoom,
        origin: Point::new(eye.x - width / 2.0 / zoom, eye.y - height / 2.0 / zoom),
    }
}

/// Le résumé d'une série de durées, en millisecondes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    /// Nombre d'images.
    pub count: usize,
    /// La moitié des images font mieux.
    pub median: f64,
    /// 95 % des images font mieux ou aussi bien.
    pub p95: f64,
    /// 99 % des images font mieux ou aussi bien.
    pub p99: f64,
    /// La plus longue.
    pub worst: f64,
}

impl Summary {
    /// Résume des durées. `None` si la série est vide.
    pub fn new(durations: impl IntoIterator<Item = f64>) -> Option<Self> {
        let mut sorted: Vec<f64> = durations.into_iter().collect();
        sorted.sort_by(f64::total_cmp);
        let rank = |share: f64| {
            let place = (share * sorted.len() as f64).ceil() as usize;
            sorted.get(place.saturating_sub(1)).copied()
        };
        Some(Self {
            count: sorted.len(),
            median: rank(0.5)?,
            p95: rank(0.95)?,
            p99: rank(0.99)?,
            worst: rank(1.0)?,
        })
    }

    /// Vrai si les deux seuils sont tenus, à `tolerance` millisecondes près.
    pub fn holds(&self, tolerance: f64) -> bool {
        self.p95 <= LIMIT_95 + tolerance && self.p99 <= LIMIT_99 + tolerance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_parcours_va_de_10_a_400_pour_cent() {
        let session = Session::new(crate::samples::generated(50).unwrap());
        let zoom = |progress| view_at(&session, progress, 800.0, 600.0).zoom;
        assert!((zoom(0.0) - 0.1).abs() < 1e-9 && (zoom(1.0) - 0.1).abs() < 1e-9);
        assert!((zoom(0.25) - 4.0).abs() < 1e-9 && (zoom(0.5) - 0.1).abs() < 1e-9);
    }

    #[test]
    fn les_rangs_sont_ceux_des_images_relevees() {
        let summary = Summary::new((1..=100).map(f64::from)).unwrap();
        assert_eq!(
            (summary.median, summary.p95, summary.p99, summary.worst),
            (50.0, 95.0, 99.0, 100.0)
        );
        assert_eq!(Summary::new([]), None);
        assert_eq!(Summary::new([4.0]).unwrap().p99, 4.0);
    }

    #[test]
    fn les_deux_seuils_comptent() {
        let with = |p95, p99| Summary {
            p95,
            p99,
            ..Summary::default()
        };
        assert!(with(16.6, 33.0).holds(0.0));
        assert!(!with(16.7, 20.0).holds(0.0) && with(16.7, 20.0).holds(1.0));
        assert!(!with(10.0, 40.0).holds(1.0));
    }
}
