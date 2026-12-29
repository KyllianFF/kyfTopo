//! Ce que montre le survol ou le choix d'un équipement : lui, ses câbles, ses voisins, et le reste qui pâlit.

use kyf_layout::Layout;
use kyf_model::{Document, ObjectId};
use kyf_scene::label::Owner;
use kyf_scene::{Scene, Shape};
use std::collections::{HashMap, HashSet};

/// Ce qu'on peut survoler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// Un équipement, par son rang dans [`Document::devices`].
    Device(usize),
    /// Un câble, par son rang dans [`Document::links`]. Un agrégat est désigné par le premier de ses câbles.
    Cable(usize),
}

/// La marque d'un équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// Au bout d'un câble de ce qui est survolé.
    Neighbour,
    /// Survolé.
    Hovered,
    /// Choisi.
    Selected,
}

impl Mark {
    /// Les trois, de la plus discrète à la plus franche.
    pub const ALL: [Self; 3] = [Self::Neighbour, Self::Hovered, Self::Selected];
}

/// Ce qui ressort du plan en ce moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Focus {
    devices: HashMap<usize, Mark>,
    cables: HashSet<usize>,
    fades: bool,
}

impl Focus {
    /// Les équipements marqués, dans un ordre quelconque.
    pub fn devices(&self) -> impl Iterator<Item = (usize, Mark)> {
        self.devices.iter().map(|(rank, mark)| (*rank, *mark))
    }

    /// La marque d'un équipement.
    pub fn mark(&self, device: usize) -> Option<Mark> {
        self.devices.get(&device).copied()
    }

    /// Les câbles épaissis, dans un ordre quelconque. Un agrégat y est une fois.
    pub fn cables(&self) -> impl Iterator<Item = usize> {
        self.cables.iter().copied()
    }

    /// Vrai si le reste du plan pâlit : au survol seulement. Survoler ce qui est déjà choisi n'y change rien.
    pub fn fades(&self) -> bool {
        self.fades
    }

    /// Vrai si un élément ressort. Il ne pâlit alors jamais.
    pub fn keeps(&self, target: Target) -> bool {
        match target {
            Target::Device(rank) => self.devices.contains_key(&rank),
            Target::Cable(rank) => self.cables.contains(&rank),
        }
    }

    /// Tout ce qui ressort.
    pub fn kept(&self) -> impl Iterator<Item = Target> {
        let devices = self.devices.keys().copied().map(Target::Device);
        devices.chain(self.cables().map(Target::Cable))
    }
}

/// Qui tient à qui dans un schéma. Calculé une fois, à l'ouverture.
pub(crate) struct Ties {
    /// Ce que représente chaque élément de la scène.
    owners: Vec<Option<Target>>,
    /// Les câbles de chaque équipement.
    cables: Vec<Vec<usize>>,
    /// Les deux équipements de chaque câble.
    ends: Vec<Option<(usize, usize)>>,
}

impl Ties {
    /// Le premier câble de l'agrégat de chaque câble.
    pub(crate) fn bundles(document: &Document, layout: &Layout) -> Vec<usize> {
        let mut bundles: Vec<usize> = (0..document.links().len()).collect();
        for cable in &layout.cables {
            if let Some(bundle) = bundles.get_mut(cable.link) {
                *bundle = cable.bundle;
            }
        }
        bundles
    }

    pub(crate) fn new(document: &Document, scene: &Scene, bundles: &[usize]) -> Self {
        let links = document.links();
        let ends: Vec<_> = links
            .iter()
            .map(|link| Some((document.rank(&link.a.device)?, document.rank(&link.b.device)?)))
            .collect();
        let mut cables = vec![Vec::new(); document.devices().len()];
        // Les câbles d'un agrégat ont les mêmes bouts : le premier suffit.
        let first = |(rank, bundle): &(usize, &usize)| rank == *bundle;
        for (rank, _) in bundles.iter().enumerate().filter(first) {
            for device in ends[rank].iter().flat_map(|(a, b)| [*a, *b]) {
                if let Some(cables) = cables.get_mut(device) {
                    cables.push(rank);
                }
            }
        }
        let ranks: HashMap<&str, usize> = links
            .iter()
            .zip(bundles)
            .map(|(link, bundle)| (link.id.as_str(), *bundle))
            .collect();
        let cable = |object: &str| ranks.get(object).copied().map(Target::Cable);
        let device = |object: &str| document.rank(&ObjectId::new(object)).map(Target::Device);
        let owner = |shape: &Shape, object: &str| match shape {
            Shape::Path { .. } | Shape::Ring { .. } => cable(object),
            Shape::Icon { .. } => device(object),
            Shape::Label(label) => match label.owner {
                Owner::Device => device(object),
                Owner::Cable => cable(object),
            },
        };
        let owners = scene
            .items
            .iter()
            .map(|item| owner(&item.shape, &item.object))
            .collect();
        Self { owners, cables, ends }
    }

    /// Ce que représente un élément de la scène.
    pub(crate) fn owner(&self, item: usize) -> Option<Target> {
        self.owners.get(item).copied().flatten()
    }

    /// Ce qui ressort pour ce survol et ce choix.
    pub(crate) fn focus(&self, hovered: Option<Target>, selected: Option<usize>) -> Focus {
        // Rester sur l'équipement qu'on vient de choisir ne doit pas pâlir le plan : on continue à travailler.
        let hovered = hovered.filter(|target| selected.map(Target::Device) != Some(*target));
        let mut focus = Focus {
            fades: hovered.is_some(),
            ..Focus::default()
        };
        if let Some(rank) = selected {
            focus.devices.insert(rank, Mark::Selected);
            focus.cables.extend(self.cables_of(rank));
        }
        let shown = match hovered {
            Some(Target::Device(rank)) => {
                focus.devices.insert(rank, Mark::Hovered);
                self.cables_of(rank)
            }
            Some(Target::Cable(ref rank)) => std::slice::from_ref(rank),
            None => &[],
        };
        for cable in shown {
            focus.cables.insert(*cable);
            for device in self
                .ends
                .get(*cable)
                .copied()
                .flatten()
                .into_iter()
                .flat_map(|(a, b)| [a, b])
            {
                focus.devices.entry(device).or_insert(Mark::Neighbour);
            }
        }
        focus
    }

    fn cables_of(&self, device: usize) -> &[usize] {
        self.cables.get(device).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;
    use kyf_model::{Aggregate, CableShape, Cabling, Device, End, Link, Medium, Position};
    use kyf_scene::{Point, View};
    use std::sync::Arc;

    fn device(id: &str, x: f64, y: f64) -> Device {
        Device::new(ObjectId::new(id), "switch", id, Position { x, y })
    }

    fn link(id: &str, a: &str, b: &str) -> Link {
        let [id, a, b] = [id, a, b].map(ObjectId::new);
        Link::new(id, a, b, Medium::MultiModeFiber)
    }

    fn session(devices: Vec<Device>, links: Vec<Link>) -> Session {
        let mut session = Session::new(Document::new("Essai", devices, links).unwrap());
        session.resize(2000.0, 2000.0);
        session
    }

    fn look(session: &mut Session, zoom: f64) {
        session.set_view(View {
            zoom,
            origin: Point::new(-300.0, -300.0),
        });
    }

    /// Des points de chaque trait dessiné, avec la direction du trait et sa demi-épaisseur, en pixels.
    fn along(session: &Session) -> Vec<(Point, Point, f64)> {
        let view = session.view();
        let mut found = Vec::new();
        for item in &session.scene().items {
            let Shape::Path { path, stroke } = &item.shape else {
                continue;
            };
            let pen = view.pen(stroke.width);
            let mut points = Vec::new();
            let start = path.draw(&pen, |step| {
                let from = points.last().copied().unwrap_or(view.to_screen(path.start()));
                step.flatten(from, |point| points.push(point));
            });
            points.insert(0, start);
            for ends in points.windows(2) {
                let (dx, dy) = (ends[1].x - ends[0].x, ends[1].y - ends[0].y);
                let length = dx.hypot(dy);
                if length > 1e-6 {
                    let middle = Point::new((ends[0].x + ends[1].x) / 2.0, (ends[0].y + ends[1].y) / 2.0);
                    found.push((middle, Point::new(dx / length, dy / length), pen.width / 2.0));
                }
            }
        }
        found
    }

    #[test]
    fn un_cable_se_prend_a_six_pixels_de_son_trait_quelle_que_soit_sa_forme() {
        for shape in [CableShape::Straight, CableShape::Angled, CableShape::Curved] {
            let mut cable = link("c", "a", "b");
            cable.shape = Some(shape);
            let mut session = session(
                vec![device("a", 0.0, 0.0), device("b", 400.0, 260.0)],
                vec![cable],
            );
            for zoom in [0.4, 1.0, 4.0] {
                look(&mut session, zoom);
                let places = along(&session);
                // Un câble à angle et une courbe ont plus d'un segment : leurs coins et leur ventre y sont.
                assert!(shape == CableShape::Straight || zoom < 1.0 || places.len() > 5);
                for (at, way, half) in places {
                    let beside =
                        |away: f64| session.target_at(Point::new(at.x - way.y * away, at.y + way.x * away));
                    for side in [1.0, -1.0] {
                        let near = beside(side * (half + 5.5));
                        assert!(near.is_some(), "{shape:?} à {zoom} en {at:?}");
                    }
                    // Loin des coins et des équipements, un pixel de plus et il échappe.
                    if shape == CableShape::Straight {
                        assert_eq!(beside(0.0), Some(Target::Cable(0)));
                        assert_eq!(beside(half + 7.0), None);
                        assert_eq!(beside(-half - 7.0), None);
                    }
                }
            }
        }
    }

    #[test]
    fn un_equipement_passe_avant_un_cable_et_le_cable_le_plus_proche_gagne() {
        let devices = vec![
            device("a", 0.0, 0.0),
            device("b", 800.0, 0.0),
            device("devant", 400.0, 0.0),
            device("c", 0.0, 140.0),
            device("d", 800.0, 140.0),
        ];
        let mut session = session(devices, vec![link("haut", "a", "b"), link("bas", "c", "d")]);
        let at =
            |session: &Session, x: f64, y: f64| session.target_at(session.view().to_screen(Point::new(x, y)));
        look(&mut session, 1.0);
        // Le câble du haut passe derrière cet équipement.
        assert_eq!(at(&session, 400.0, 0.0), Some(Target::Device(2)));
        assert_eq!(at(&session, 200.0, 3.0), Some(Target::Cable(0)));
        assert_eq!(at(&session, 200.0, 70.0), None);
        // De loin, les deux zones de prise se touchent, et un équipement garde ses seize pixels.
        look(&mut session, 0.07);
        assert_eq!(at(&session, 220.0, 60.0), Some(Target::Cable(0)));
        assert_eq!(at(&session, 220.0, 80.0), Some(Target::Cable(1)));
        assert_eq!(at(&session, 100.0, 0.0), Some(Target::Device(0)));
    }

    /// Un agrégat de quatre ports : un seul câble dans le document, ou un par port.
    fn bundle(cables: usize) -> Session {
        let port = |rank: usize| ObjectId::new(format!("p{rank}"));
        let end = |device: &str, rank| End {
            device: ObjectId::new(device),
            interface: Some(port(rank)),
        };
        let mut links = vec![link("seul", "a", "c")];
        for rank in 0..cables {
            let id = ObjectId::new(format!("g{rank}"));
            links.push(Link::new(id, end("a", rank), end("b", rank), Medium::Dac));
        }
        let aggregate = |id: &str, device: &str| {
            Aggregate::new(
                ObjectId::new(id),
                ObjectId::new(device),
                "Po1",
                (0..4).map(port).collect(),
            )
        };
        let devices = vec![
            device("a", 0.0, 0.0),
            device("b", 500.0, 0.0),
            device("c", 0.0, 500.0),
        ];
        let document = Document::new("Essai", devices, links)
            .and_then(|document| document.with_aggregates(vec![aggregate("x", "a"), aggregate("y", "b")]))
            .unwrap()
            .with_cabling(Cabling::default());
        let mut session = Session::new(document);
        session.resize(4000.0, 4000.0);
        session
    }

    #[test]
    fn un_agregat_se_survole_d_un_bloc() {
        for cables in [1, 4] {
            let mut session = bundle(cables);
            let ring = session.scene().items.iter().find_map(|item| match item.shape {
                Shape::Ring { ellipse, .. } => Some(ellipse),
                _ => None,
            });
            let ring = ring.unwrap();
            for zoom in [0.3, 1.0, 4.0] {
                look(&mut session, zoom);
                let at = |x: f64, y: f64| session.target_at(session.view().to_screen(Point::new(x, y)));
                // Les traits et ce qui est entre eux, d'un bord à l'autre.
                for step in 0..=48 {
                    let y = ring.center.y - 12.0 + f64::from(step) / 2.0;
                    assert_eq!(
                        at(150.0, y),
                        Some(Target::Cable(1)),
                        "{cables} câbles, {y} à {zoom}"
                    );
                }
                // Le haut de l'ellipse dépasse des traits.
                let top = ring.center.y - ring.radii.0;
                assert_eq!(at(ring.center.x, top), Some(Target::Cable(1)));
                assert_eq!(at(150.0, ring.center.y - 12.0 - 12.0 / zoom), None);
            }
            session.hover_at(Some(session.view().to_screen(ring.center)));
            let focus = session.focus();
            assert_eq!(focus.cables().collect::<Vec<_>>(), [1]);
            assert_eq!(
                [0, 1, 2].map(|rank| focus.mark(rank)),
                [Some(Mark::Neighbour), Some(Mark::Neighbour), None]
            );
            // Tous les éléments de l'agrégat, ellipse comprise, tiennent au même.
            let kept = session
                .shown(0.0)
                .filter(|(_, target)| *target == Some(Target::Cable(1)));
            assert_eq!(kept.count(), 5);
        }
    }

    #[test]
    fn les_cables_et_les_voisins_sont_ceux_du_document() {
        let mut session = Session::new(crate::samples::generated(500).unwrap());
        session.resize(1000.0, 1000.0);
        let document = session.document().clone();
        let ends = |link: &Link| [&link.a.device, &link.b.device].map(|id| document.rank(id).unwrap());
        for (rank, device) in document.devices().iter().enumerate().step_by(7) {
            session.reveal(&device.id);
            session.select(None);
            session.hover_at(Some(Point::new(500.0, 500.0)));
            assert_eq!(session.hovered(), Some(Target::Device(rank)));
            let focus = session.focus();
            assert!(focus.fades());
            let own = document.links().iter().filter(|link| ends(link).contains(&rank));
            let mut near: HashSet<usize> = own.flat_map(ends).collect();
            near.remove(&rank);
            assert_eq!(focus.mark(rank), Some(Mark::Hovered));
            let marked: HashSet<usize> = focus
                .devices()
                .filter_map(|(device, mark)| (mark == Mark::Neighbour).then_some(device))
                .collect();
            assert_eq!(marked, near, "{}", device.name);
            // Chaque élément de la scène ressort si son câble touche l'équipement, et pas autrement.
            for (item, target) in session.shown(1e9) {
                if let Some(Target::Cable(_)) = target {
                    let link = document
                        .links()
                        .iter()
                        .find(|link| link.id.as_str() == &*item.object);
                    let touches = ends(link.unwrap()).contains(&rank);
                    assert_eq!(target.is_some_and(|target| focus.keeps(target)), touches);
                }
            }
        }
    }

    #[test]
    fn rien_ne_palit_une_fois_choisi() {
        let devices = vec![
            device("a", 0.0, 0.0),
            device("b", 400.0, 0.0),
            device("c", 0.0, 400.0),
        ];
        let mut session = session(devices, vec![link("ab", "a", "b")]);
        look(&mut session, 1.0);
        let at = |session: &Session, x: f64, y: f64| Some(session.view().to_screen(Point::new(x, y)));
        let over = at(&session, 0.0, 0.0);
        session.hover_at(over);
        assert!(session.focus().fades());
        session.select_at(over.unwrap());
        // Le pointeur n'a pas bougé : l'équipement est survolé et choisi.
        let focus = session.focus();
        assert!(!focus.fades() && focus.keeps(Target::Cable(0)));
        assert_eq!([0, 1].map(|rank| focus.mark(rank)), [Some(Mark::Selected), None]);
        // Survoler autre chose pâlit le reste, jamais ce qui est choisi.
        let over = at(&session, 0.0, 400.0);
        session.hover_at(over);
        let focus = session.focus();
        assert!(focus.fades() && focus.keeps(Target::Device(0)) && focus.keeps(Target::Cable(0)));
        assert_eq!(
            [0, 2].map(|rank| focus.mark(rank)),
            [Some(Mark::Selected), Some(Mark::Hovered)]
        );
        // Il reste choisi au bout d'un câble survolé.
        let over = at(&session, 200.0, 0.0);
        session.hover_at(over);
        let focus = session.focus();
        assert_eq!(
            [0, 1].map(|rank| focus.mark(rank)),
            [Some(Mark::Selected), Some(Mark::Neighbour)]
        );
        session.hover_at(None);
        assert!(!session.focus().fades());
    }

    #[test]
    fn bouger_sur_la_meme_cible_ne_recalcule_rien() {
        let mut session = session(
            vec![device("a", 0.0, 0.0), device("b", 400.0, 0.0)],
            vec![link("ab", "a", "b")],
        );
        look(&mut session, 1.0);
        session.hover_at(Some(Point::new(300.0, 300.0)));
        let before = Arc::clone(session.focus());
        for step in 0..20 {
            session.hover_at(Some(Point::new(290.0 + f64::from(step), 300.0)));
            session.select(None);
        }
        assert!(Arc::ptr_eq(&before, session.focus()));
    }
}
