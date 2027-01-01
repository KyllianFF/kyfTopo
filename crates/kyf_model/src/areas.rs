//! Les zones : un cadre nommé, derrière les équipements, comme une baie, un étage ou une DMZ.

use crate::{
    Color, Counted, Document, Listed, ModelError, ObjectId, Position, has_valid_group, is_within, size,
};

/// Caractères du nom d'une zone, au plus.
pub const MAX_AREA_NAME: usize = 120;
/// Plus petit côté d'une zone ou d'une note.
pub const MIN_SIDE: f64 = 1.0;
/// Plus grand côté d'une zone ou d'une note : le plan entier.
pub const MAX_SIDE: f64 = 200_000.0;

/// Une largeur et une hauteur, dans l'unité du plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    /// Vers la droite.
    pub width: f64,
    /// Vers le bas.
    pub height: f64,
}

impl Extent {
    /// Vrai si chaque côté est un nombre de [`MIN_SIDE`] à [`MAX_SIDE`].
    pub fn is_valid(self) -> bool {
        let sides = MIN_SIDE..=MAX_SIDE;
        sides.contains(&self.width) && sides.contains(&self.height)
    }
}

/// Ce qu'est une zone. Sa couleur de départ en vient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AreaKind {
    /// Une zone de réseau.
    #[default]
    Zone,
    /// Un site.
    Site,
    /// Un bâtiment.
    Building,
    /// Une salle.
    Room,
    /// Un simple regroupement.
    Group,
}

/// La forme d'une zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AreaShape {
    /// Un rectangle.
    #[default]
    Rectangle,
    /// Un rectangle aux coins ronds.
    Rounded,
}

/// Une zone. Elle n'a pas de liste de ce qu'elle contient : voir [`Area::holds`].
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Sa page ; `None` : la première. Une page qui n'est pas dans le document est refusée.
    pub page: Option<ObjectId>,
    /// Ce qu'elle est.
    pub kind: AreaKind,
    /// Sa forme.
    pub shape: AreaShape,
    /// Son nom, [`MAX_AREA_NAME`] caractères au plus. Il peut être vide.
    pub name: String,
    /// Son centre.
    pub position: Position,
    /// Sa largeur et sa hauteur.
    pub size: Extent,
    /// Sa couleur ; sinon celle de sa sorte.
    pub color: Option<Color>,
    /// Vrai si elle ne se déplace pas.
    pub locked: bool,
    /// Ce qui porte le même groupe se choisit ensemble.
    pub group: Option<ObjectId>,
}

impl Area {
    /// Une zone rectangulaire sans nom, sur la première page.
    pub fn new(id: ObjectId, position: Position, size: Extent) -> Self {
        Self {
            id,
            page: None,
            kind: AreaKind::default(),
            shape: AreaShape::default(),
            name: String::new(),
            position,
            size,
            color: None,
            locked: false,
            group: None,
        }
    }

    /// Vrai si ce point est dedans, bord compris. Une zone contient ce dont le centre est dedans, sur la même page.
    pub fn holds(&self, point: Position) -> bool {
        (point.x - self.position.x).abs() <= self.size.width / 2.0
            && (point.y - self.position.y).abs() <= self.size.height / 2.0
    }
}

impl Document {
    /// Le même document, avec ces zones.
    ///
    /// # Errors
    /// Trop de zones, un identifiant en double, une page absente, une place hors du plan, un nom trop long ou des côtés hors de
    /// leurs bornes ; ou un document trop gros.
    pub fn with_areas(mut self, areas: Vec<Area>) -> Result<Self, ModelError> {
        Counted::Areas.allows(areas.len())?;
        self.has_new_ids(areas.iter().map(|area| &area.id), Listed::Areas)?;
        for area in &areas {
            self.has_page(&area.id, area.page.as_ref())?;
            if !area.position.is_valid() {
                return Err(ModelError::InvalidPosition(area.id.clone()));
            }
            if !area.size.is_valid() || !is_within(&area.name, MAX_AREA_NAME) {
                return Err(ModelError::InvalidArea(area.id.clone()));
            }
            has_valid_group(&area.id, area.group.as_ref())?;
        }
        let unsaid = self.unsaid();
        self.sizes.areas = size::lines("areas", &areas, |area| {
            size::area(area) + if area.page.is_none() { unsaid } else { 0 }
        });
        self.areas = areas;
        self.within_size()
    }

    /// Les zones, dans l'ordre du document : la dernière est dessinée au-dessus des autres.
    pub fn areas(&self) -> &[Area] {
        &self.areas
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, MAX_COORDINATE, MAX_OBJECTS, Page};

    fn at(x: f64, y: f64) -> Position {
        Position { x, y }
    }

    fn area(id: &str) -> Area {
        let size = Extent {
            width: 100.0,
            height: 40.0,
        };
        Area::new(ObjectId::new(id), at(10.0, 20.0), size)
    }

    #[test]
    fn une_zone_contient_ce_dont_le_centre_est_dedans() {
        let area = area("z");
        for point in [at(10.0, 20.0), at(60.0, 40.0), at(-40.0, 0.0)] {
            assert!(area.holds(point), "{point:?}");
        }
        for point in [at(60.1, 20.0), at(10.0, -0.1), at(f64::NAN, 20.0)] {
            assert!(!area.holds(point), "{point:?}");
        }
    }

    #[test]
    fn une_zone_hors_des_bornes_est_refusee() {
        let page = Page {
            id: ObjectId::new("p"),
            name: String::new(),
        };
        let device = Device::new(ObjectId::new("a"), "switch", "a", Position::default());
        let document = Document::paged("", vec![page], vec![device], vec![]).unwrap();
        let with = |spoil: fn(&mut Area)| {
            let mut own = area("z");
            spoil(&mut own);
            let refused = document.clone().with_areas(vec![area("y"), own]);
            refused.map_or_else(|error| error.code(), |_| "")
        };
        assert_eq!(with(|_| ()), "");
        assert_eq!(with(|own| own.page = Some(ObjectId::new("p"))), "");
        assert_eq!(with(|own| own.name = "é".repeat(MAX_AREA_NAME)), "");
        assert_eq!(with(|own| own.name = "é".repeat(MAX_AREA_NAME + 1)), "MDL-018");
        for taken in ["y", "a", "p"] {
            let mut own = area(taken);
            own.name = taken.to_owned();
            let refused = document.clone().with_areas(vec![area("y"), own]);
            assert_eq!(refused.unwrap_err().code(), "MDL-001", "{taken}");
        }
        assert_eq!(with(|own| own.id = ObjectId::new("")), "MDL-011");
        assert_eq!(with(|own| own.page = Some(ObjectId::new("q"))), "MDL-015");
        assert_eq!(with(|own| own.position.x = MAX_COORDINATE + 1.0), "MDL-003");
        for side in [0.0, -5.0, 0.5, MAX_SIDE + 1.0, f64::NAN, f64::INFINITY] {
            let mut own = area("z");
            own.size.height = side;
            let refused = document.clone().with_areas(vec![own]);
            assert_eq!(refused.unwrap_err().code(), "MDL-018", "{side}");
        }
        assert_eq!(with(|own| own.group = Some(ObjectId::new("g"))), "");
        assert_eq!(with(|own| own.group = Some(ObjectId::new(""))), "MDL-021");
        assert_eq!(
            with(|own| own.group = Some(ObjectId::new("g".repeat(65)))),
            "MDL-021"
        );
    }

    #[test]
    fn les_zones_ont_leur_nombre() {
        let many = |count: usize| {
            let areas = (0..count).map(|rank| area(&format!("z{rank}"))).collect();
            Document::default().with_areas(areas)
        };
        assert!(many(MAX_OBJECTS).is_ok());
        let refused = many(MAX_OBJECTS + 1).unwrap_err();
        assert_eq!(refused, ModelError::TooMany(Counted::Areas));
    }
}
