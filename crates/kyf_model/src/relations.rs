//! Les relations : ce qui lie deux équipements sans être un câble, comme un hébergement ou une sauvegarde.

use crate::{
    Counted, Document, Link, Listed, MAX_WAYPOINTS, ModelError, ObjectId, Position, is_within, pages, size,
};

/// Caractères du nom d'une relation, au plus.
pub const MAX_RELATION_NAME: usize = 120;

/// Ce qui lie les deux équipements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RelationKind {
    /// Le premier dépend du second.
    #[default]
    Dependency,
    /// Le premier héberge le second.
    Hosting,
    /// Membres d'une même grappe.
    Cluster,
    /// Les deux d'une paire.
    HighAvailability,
    /// Une association Wi-Fi.
    Wifi,
    /// Un tunnel.
    Vpn,
    /// Une liaison d'opérateur.
    Carrier,
    /// Un accès à du stockage.
    Storage,
    /// Un volume.
    Volume,
    /// Un réseau de conteneurs.
    ContainerNetwork,
    /// Un échange de données.
    DataFlow,
    /// Une administration.
    Management,
    /// Une authentification.
    Authentication,
    /// Le premier garde une copie de ses données sur le second.
    Backup,
    /// Le premier regarde si le second marche.
    Monitoring,
}

impl RelationKind {
    /// Vrai si elle se lit pareil dans les deux sens : elle n'a alors pas de flèche.
    pub fn is_mutual(self) -> bool {
        match self {
            Self::Cluster
            | Self::HighAvailability
            | Self::Wifi
            | Self::Vpn
            | Self::Carrier
            | Self::ContainerNetwork => true,
            Self::Dependency
            | Self::Hosting
            | Self::Storage
            | Self::Volume
            | Self::DataFlow
            | Self::Management
            | Self::Authentication
            | Self::Backup
            | Self::Monitoring => false,
        }
    }
}

/// Si une chose est en service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Status {
    /// En service.
    #[default]
    Active,
    /// Prévu.
    Planned,
    /// En maintenance.
    Maintenance,
    /// Hors service.
    Down,
}

/// Une relation entre deux équipements.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Ce qui les lie.
    pub kind: RelationKind,
    /// Le premier équipement.
    pub a: ObjectId,
    /// Le second.
    pub b: ObjectId,
    /// Son nom, [`MAX_RELATION_NAME`] caractères au plus. Il peut être vide.
    pub name: String,
    /// La page de [`Relation::waypoints`] ; `None` : la première. Comme un câble, elle se dessine sur chaque page où sont ses deux
    /// équipements.
    pub page: Option<ObjectId>,
    /// Les points par où elle passe, du premier au second. [`MAX_WAYPOINTS`] au plus.
    pub waypoints: Vec<Position>,
    /// Ses points sur les autres pages.
    pub elsewhere: Vec<Course>,
    /// Si elle est en service.
    pub status: Status,
}

/// Les points d'une relation sur une autre page que la sienne. Un document n'en accepte pas de vide.
#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// La page.
    pub page: ObjectId,
    /// Comme [`Relation::waypoints`], sur cette page.
    pub waypoints: Vec<Position>,
}

impl Relation {
    /// Une relation sans nom, en service.
    pub fn new(id: ObjectId, kind: RelationKind, a: ObjectId, b: ObjectId) -> Self {
        Self {
            id,
            kind,
            a,
            b,
            name: String::new(),
            page: None,
            waypoints: Vec::new(),
            elsewhere: Vec::new(),
            status: Status::Active,
        }
    }

    /// Points de passage, toutes pages comprises.
    fn waypoint_count(&self) -> usize {
        let others = self.elsewhere.iter().map(|course| course.waypoints.len());
        self.waypoints.len() + others.sum::<usize>()
    }
}

impl Document {
    /// Le même document, avec ces relations.
    ///
    /// # Errors
    /// Trop de relations, un identifiant en double, un équipement ou une page absents, un nom trop long, un tracé hors des bornes, ou deux
    /// sur la même page ; trop de points ou de tracés avec ceux des câbles ; ou un document trop gros.
    pub fn with_relations(mut self, relations: Vec<Relation>) -> Result<Self, ModelError> {
        Counted::Relations.allows(relations.len())?;
        self.has_new_ids(relations.iter().map(|relation| &relation.id), Listed::Relations)?;
        if !relations.is_empty() {
            let own = relations.iter().map(Relation::waypoint_count);
            let links = self.links.iter().map(Link::waypoint_count);
            Counted::Waypoints.allows(own.chain(links).sum())?;
            let own = relations.iter().map(|relation| relation.elsewhere.len());
            let links = self.links.iter().map(|link| link.elsewhere.len());
            Counted::Traces.allows(own.chain(links).sum())?;
        }
        for relation in &relations {
            for device in [&relation.a, &relation.b] {
                if !self.index.contains_key(device) {
                    return Err(ModelError::MissingDevice {
                        link: relation.id.clone(),
                        device: device.clone(),
                    });
                }
            }
            if !is_within(&relation.name, MAX_RELATION_NAME) {
                return Err(ModelError::InvalidRelation(relation.id.clone()));
            }
            let others = relation.elsewhere.iter().map(|course| &course.waypoints);
            for points in [&relation.waypoints].into_iter().chain(others) {
                if points.len() > MAX_WAYPOINTS || !points.iter().all(|point| point.is_valid()) {
                    return Err(ModelError::InvalidRoute(relation.id.clone()));
                }
            }
            pages::of_relation(&self.page_index, relation)?;
        }
        let unsaid = self.unsaid();
        self.sizes.relations = size::lines("relations", &relations, |own| {
            size::relation(own) + if own.page.is_none() { unsaid } else { 0 }
        });
        self.relations = relations;
        self.within_size()
    }

    /// Les relations, dans l'ordre du document.
    pub fn relations(&self) -> &[Relation] {
        &self.relations
    }

    /// Points de passage de tous ses câbles et de toutes ses relations, pages réunies.
    pub fn waypoint_count(&self) -> usize {
        let relations = self.relations.iter().map(Relation::waypoint_count);
        self.links.iter().map(Link::waypoint_count).chain(relations).sum()
    }

    /// Tracés de tous ses câbles et de toutes ses relations hors de leur propre page.
    pub fn trace_count(&self) -> usize {
        let relations = self.relations.iter().map(|relation| relation.elsewhere.len());
        let links = self.links.iter().map(|link| link.elsewhere.len());
        links.chain(relations).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, MAX_ALL_WAYPOINTS, MAX_OBJECTS, Medium, Page};

    fn id(text: &str) -> ObjectId {
        ObjectId::new(text)
    }

    fn document() -> Document {
        let device = |name: &str| Device::new(id(name), "switch", name, Position::default());
        let mut link = Link::new(id("l"), id("a"), id("b"), Medium::Copper);
        link.waypoints = vec![Position::default(); MAX_WAYPOINTS];
        Document::new("", vec![device("a"), device("b")], vec![link]).unwrap()
    }

    fn relation(name: &str) -> Relation {
        Relation::new(id(name), RelationKind::Hosting, id("a"), id("b"))
    }

    #[test]
    fn une_relation_hors_des_bornes_est_refusee() {
        let with = |spoil: fn(&mut Relation)| {
            let mut own = relation("r");
            spoil(&mut own);
            let refused = document().with_relations(vec![relation("s"), own]);
            refused.map_or_else(|error| error.code(), |_| "")
        };
        assert_eq!(with(|_| ()), "");
        // Un équipement peut dépendre de lui-même, comme un câble peut y revenir.
        assert_eq!(with(|own| own.b = own.a.clone()), "");
        assert_eq!(with(|own| own.b = id("z")), "MDL-002");
        // Un câble n'est pas un équipement.
        assert_eq!(with(|own| own.a = id("l")), "MDL-002");
        for taken in ["a", "l", "s"] {
            let refused = document().with_relations(vec![relation("s"), relation(taken)]);
            assert_eq!(refused.unwrap_err().code(), "MDL-001", "{taken}");
        }
        assert_eq!(
            with(|own| own.name = "é".repeat(MAX_RELATION_NAME + 1)),
            "MDL-020"
        );
        let points = |own: &mut Relation| own.waypoints = vec![Position::default(); MAX_WAYPOINTS + 1];
        assert_eq!(with(points), "MDL-004");
        let lost = |own: &mut Relation| own.waypoints = vec![Position { x: f64::NAN, y: 0.0 }];
        assert_eq!(with(lost), "MDL-004");
    }

    #[test]
    fn une_relation_se_trace_page_par_page() {
        let pages = ["p", "q"].map(|name| Page {
            id: id(name),
            name: String::new(),
        });
        let device = Device::new(id("a"), "switch", "a", Position::default());
        let document = Document::paged("", pages.to_vec(), vec![device], vec![]).unwrap();
        let with = |home: Option<&str>, others: &[(&str, usize)]| {
            let mut own = Relation::new(id("r"), RelationKind::Vpn, id("a"), id("a"));
            own.page = home.map(id);
            let others = others.iter().map(|(page, count)| Course {
                page: id(page),
                waypoints: vec![Position::default(); *count],
            });
            own.elsewhere = others.collect();
            let refused = document.clone().with_relations(vec![own]);
            refused.map_or_else(|error| error.code(), |_| "")
        };
        assert_eq!(with(None, &[("q", 1)]), "");
        assert_eq!(with(Some("q"), &[("p", MAX_WAYPOINTS)]), "");
        assert_eq!(with(None, &[("q", MAX_WAYPOINTS + 1)]), "MDL-004");
        assert_eq!(with(Some("z"), &[]), "MDL-015");
        assert_eq!(with(None, &[("z", 1)]), "MDL-015");
        // Vide, sur sa propre page, ou deux fois sur la même.
        assert_eq!(with(None, &[("q", 0)]), "MDL-017");
        assert_eq!(with(None, &[("p", 1)]), "MDL-017");
        assert_eq!(with(None, &[("q", 1), ("q", 1)]), "MDL-017");
    }

    #[test]
    fn les_relations_ont_leur_nombre_et_leurs_points_comptent_avec_ceux_des_cables() {
        let many = |count: usize, points: usize| {
            let relations = (0..count).map(|rank| Relation {
                waypoints: vec![Position::default(); points],
                ..relation(&format!("r{rank}"))
            });
            document().with_relations(relations.collect())
        };
        assert!(many(MAX_OBJECTS, 0).is_ok());
        let refused = many(MAX_OBJECTS + 1, 0).unwrap_err();
        assert_eq!(refused, ModelError::TooMany(Counted::Relations));
        // Le câble en a déjà autant qu'une relation.
        let full = MAX_ALL_WAYPOINTS / MAX_WAYPOINTS - 1;
        let whole = many(full, MAX_WAYPOINTS).unwrap();
        assert_eq!(whole.waypoint_count(), MAX_ALL_WAYPOINTS);
        let refused = many(full + 1, MAX_WAYPOINTS).unwrap_err();
        assert_eq!(refused, ModelError::TooMany(Counted::Waypoints));
    }
}
