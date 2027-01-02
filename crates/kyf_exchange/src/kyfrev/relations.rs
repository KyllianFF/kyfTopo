//! Les relations d'un schéma de kyfRev : ce qui lie deux équipements sans être un câble.
//!
//! Seuls les genres vus dans de vrais fichiers de kyfRev ont leur sorte ici. Une relation d'un autre genre se compte et reste dans le fichier
//! d'origine : deviner lui donnerait un sens qu'elle n'a pas.

use super::details::Said;
use super::labels::Losses;
use super::pages::{Plan, is_named};
use super::raw::{List, Loose, RawPoints};
use super::{Omission, Report, details, interface_id, read_points};
use kyf_model::{MAX_RELATION_NAME, ObjectId, Relation, RelationKind};
use std::collections::HashSet;

/// Les genres de kyfRev, avec leur sorte. L'écriture s'en sert aussi.
pub const KINDS: [(&str, RelationKind); 3] = [
    ("flux", RelationKind::DataFlow),
    ("haute-disponibilite", RelationKind::HighAvailability),
    ("tunnel", RelationKind::Vpn),
];

#[derive(Default, serde::Deserialize)]
pub struct RawRelation {
    #[serde(default)]
    id: Loose<Box<str>>,
    #[serde(default)]
    genre: Loose<Box<str>>,
    #[serde(default)]
    de: Loose<Box<str>>,
    #[serde(default)]
    vers: Loose<Box<str>>,
    #[serde(default)]
    nom: Said,
    #[serde(default)]
    statut: Loose<Box<str>>,
    #[serde(default)]
    points: RawPoints,
    /// La page de ses points, comme pour un câble.
    #[serde(default, rename = "pageDuTrace")]
    page: Loose<Box<str>>,
}

/// Une relation reprise.
pub struct Found {
    /// Sa page n'y est pas encore dite.
    pub relation: Relation,
    /// Le rang de la page de ses points.
    pub page: usize,
    /// Les pages où elle se dessine, dans l'ordre.
    pub pages: Vec<usize>,
}

/// Lit les relations. `rank` donne le compte rendu de ce qui est sur ces pages ; `left` : les points de passage que le schéma peut encore
/// avoir. Le second compte dit, dans l'ordre du fichier, lesquelles sont reprises, et où chacune se dit.
pub fn read(
    list: Loose<List<Loose<RawRelation>>>,
    plan: &Plan,
    ids: &mut HashSet<ObjectId>,
    left: &mut usize,
    apart: &mut Report,
    mut tell: impl FnMut(&[usize], &Report) -> usize,
) -> (Vec<Found>, Vec<Option<usize>>) {
    let mut wrong = false;
    let list = list.take(&mut wrong).unwrap_or_default();
    apart.add(
        Omission::Relations,
        usize::from(wrong) + list.total - list.items.len(),
    );
    let (mut found, mut taken) = (Vec::new(), Vec::new());
    let mut next = 0;
    for raw in list.items {
        let Some((raw, [a, b], pages)) = ends(raw, plan) else {
            apart.add(Omission::Relations, 1);
            taken.push(None);
            continue;
        };
        let spots = if pages.is_empty() {
            vec![plan.home(&a)]
        } else {
            pages.clone()
        };
        let mut report = Report::default();
        let kind = raw.genre.as_ref().take(&mut false);
        let kind = KINDS
            .iter()
            .find(|(word, _)| kind.is_some_and(|kind| kind.trim() == *word));
        let Some((_, kind)) = kind.filter(|_| a != b) else {
            report.add(Omission::Relations, 1);
            tell(&spots, &report);
            taken.push(None);
            continue;
        };
        let mut losses = Losses::default();
        let id = raw.id.take(&mut losses.wrong);
        let id = id.and_then(|id| interface_id(&id)).filter(|id| !ids.contains(id));
        let id = id.unwrap_or_else(|| details::fresh("relation-", ids, &mut next));
        ids.insert(id.clone());
        let mut altered = false;
        let mut waypoints = read_points(&raw.points, &mut altered);
        if waypoints.len() > *left {
            waypoints = Vec::new();
            altered = true;
        }
        *left -= waypoints.len();
        let named = raw.page.take(&mut losses.wrong);
        let page = named.as_deref().and_then(|page| plan.page(page));
        report.add(
            Omission::StrayObjects,
            usize::from(page.is_none() && is_named(named.as_deref())),
        );
        let page = page.filter(|page| pages.contains(page));
        let page = page.or(spots.first().copied()).unwrap_or(0);
        let relation = Relation {
            name: losses.said(raw.nom, MAX_RELATION_NAME),
            status: losses.status(raw.statut),
            waypoints,
            ..Relation::new(id, *kind, a, b)
        };
        report.add_losses(losses);
        report.add(Omission::ShortenedRoutes, usize::from(altered));
        taken.push(Some(tell(&spots, &report)));
        found.push(Found {
            relation,
            page,
            pages,
        });
    }
    (found, taken)
}

/// Ses deux équipements, et les pages qu'ils ont en commun. `None` s'il en manque un.
fn ends(raw: Loose<RawRelation>, plan: &Plan) -> Option<(RawRelation, [ObjectId; 2], Vec<usize>)> {
    let Loose::Read(raw) = raw else { return None };
    let end = |end: &Loose<Box<str>>| interface_id(end.as_ref().take(&mut false)?);
    let (a, b) = (end(&raw.de)?, end(&raw.vers)?);
    let pages = plan.common([&a, &b])?;
    Some((raw, [a, b], pages))
}
