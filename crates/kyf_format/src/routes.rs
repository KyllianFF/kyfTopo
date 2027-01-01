//! Les routes des câbles à angle, page par page.

use kyf_model::{MAX_COORDINATE, MAX_LANDING, ObjectId};
use std::collections::HashMap;

/// La forme d'une route : voir [`Route`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RouteShape {
    /// Vertical, horizontal, vertical.
    VerticalZ,
    /// Horizontal, vertical, horizontal.
    HorizontalZ,
    /// Vertical, puis horizontal.
    VerticalL,
    /// Horizontal, puis vertical.
    HorizontalL,
}

/// La route que le plan a trouvée pour un câble à angle, du premier bout au second. Ce n'est qu'un souvenir : sans elle, le
/// schéma s'ouvre, et le câble en choisit une autre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    /// Sa forme.
    pub shape: RouteShape,
    /// Décalage du premier segment, sur le côté de l'équipement.
    pub start: f64,
    /// Décalage du dernier.
    pub end: f64,
    /// Décalage du segment du milieu.
    pub middle: f64,
    /// Place du segment du milieu, si elle est décidée.
    pub landing: Option<f64>,
}

impl Route {
    pub(crate) fn is_valid(&self) -> bool {
        [self.start, self.end, self.middle]
            .iter()
            .all(|shift| shift.abs() <= MAX_COORDINATE)
            && self.landing.is_none_or(|place| place.abs() <= MAX_LANDING)
    }
}

/// Les routes connues, par page puis par câble. Une page se donne par son rang dans le document qui s'écrit ou se lit ; un schéma d'une
/// seule page n'a que le rang 0. Réunies d'un itérateur, elles sont toutes sur la première page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Routes(Vec<HashMap<ObjectId, Route>>);

impl Routes {
    /// Aucune route.
    pub fn new() -> Self {
        Self::default()
    }

    /// La route de ce câble sur la page de ce rang.
    pub fn get(&self, page: usize, link: &ObjectId) -> Option<&Route> {
        self.0.get(page)?.get(link)
    }

    /// Retient la route de ce câble sur la page de ce rang.
    pub fn set(&mut self, page: usize, link: ObjectId, route: Route) {
        if self.0.len() <= page {
            self.0.resize_with(page + 1, HashMap::new);
        }
        if let Some(own) = self.0.get_mut(page) {
            own.insert(link, route);
        }
    }

    /// Ne garde que les routes que `keep` accepte, d'après le rang de leur page et leur câble.
    pub(crate) fn retain(&mut self, keep: impl Fn(usize, &ObjectId) -> bool) {
        for (page, own) in self.0.iter_mut().enumerate() {
            own.retain(|link, _| keep(page, link));
        }
        while self.0.last().is_some_and(HashMap::is_empty) {
            self.0.pop();
        }
    }

    /// Toutes les routes, avec le rang de leur page et leur câble.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &ObjectId, &Route)> {
        let pages = self.0.iter().enumerate();
        pages.flat_map(|(page, own)| own.iter().map(move |(link, route)| (page, link, route)))
    }

    /// Combien il y en a, toutes pages réunies.
    pub fn len(&self) -> usize {
        self.0.iter().map(HashMap::len).sum()
    }

    /// Vrai s'il n'y en a aucune.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl FromIterator<(ObjectId, Route)> for Routes {
    fn from_iter<I: IntoIterator<Item = (ObjectId, Route)>>(routes: I) -> Self {
        let first: HashMap<ObjectId, Route> = routes.into_iter().collect();
        Self(if first.is_empty() { Vec::new() } else { vec![first] })
    }
}
