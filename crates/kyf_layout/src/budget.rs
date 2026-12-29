//! Ce qu'un tracé se permet. Un vrai schéma est très loin de ces limites ; un fichier hostile, qui les dépasse, s'ouvre
//! quand même en quelques secondes et sans remplir la mémoire, avec un dessin plus simple.

use crate::bundles::Bundle;
use crate::trace::Course;

/// Points de tous les tracés d'un document, traits d'agrégat compris, au plus. Chaque câble en a de toute façon quelques
/// uns, 35 au plus : seuls ses points de passage et ses traits sont limités.
pub const MAX_POINTS: usize = 1_500_000;

/// Ce qui a été simplifié, parce que le document demande trop de travail. Rien, pour un vrai schéma.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shortcuts {
    /// Aucun agrégat n'a un trait par port.
    pub strands: bool,
    /// Tant de câbles ne passent pas par leurs points de passage.
    pub waypoints: usize,
    /// Des câbles ont leur route habituelle, sans éviter les autres.
    pub routes: bool,
    /// Aucun croisement n'a de pont.
    pub bridges: bool,
    /// Des noms ou des adresses ne s'écrivent pas : les placer tous aurait pris trop de temps.
    pub labels: bool,
}

impl Shortcuts {
    /// Vrai si le tracé est complet.
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// Ôte ce qui ferait trop de points : d'abord les traits des agrégats, puis les points de passage des câbles qui
/// dépassent, dans l'ordre du document.
pub fn simplify(courses: &mut [Course], bundles: &mut [Option<Bundle>], most: usize) -> Shortcuts {
    let mut shortcuts = Shortcuts::default();
    let points = |course: &Course| course.most_points(course.waypoints.len());
    let lines = |bundle: &Option<Bundle>| match bundle {
        // L'axe est gardé avec les traits.
        Some(bundle) if bundle.strands > 1 => 1 + bundle.strands,
        _ => 1,
    };
    let total: usize = courses
        .iter()
        .zip(&*bundles)
        .map(|(course, bundle)| points(course) * lines(bundle))
        .sum();
    if total <= most {
        return shortcuts;
    }
    for bundle in bundles.iter_mut().flatten() {
        shortcuts.strands |= bundle.strands > 1;
        bundle.strands = 1;
    }
    let least: usize = courses.iter().map(|course| course.most_points(0)).sum();
    let mut left = most.saturating_sub(least);
    for course in courses.iter_mut().filter(|course| !course.waypoints.is_empty()) {
        let more = points(course).saturating_sub(course.most_points(0));
        if more <= left {
            left -= more;
        } else {
            course.waypoints = &[];
            shortcuts.waypoints += 1;
        }
    }
    shortcuts
}
