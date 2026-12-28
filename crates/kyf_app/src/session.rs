//! Le schéma ouvert et sa vue.

use kyf_model::{Device, Document, ObjectId};
use kyf_scene::{Item, MAX_ZOOM, MIN_STROKE, MIN_ZOOM, Point, Rect, Scene, Shape, View};
use std::ops::RangeInclusive;

/// Zooms où s'arrêtent les boutons et les touches.
const ZOOM_STEPS: [f64; 16] = [
    0.01, 0.02, 0.03, 0.05, 0.1, 0.15, 0.25, 0.35, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0,
];
/// Côté minimal de la zone cliquable d'un équipement, en pixels d'écran.
const MIN_TARGET: f64 = 16.0;

/// Place réservée aux barres quand on cadre le plan, en pixels d'écran.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    /// À gauche et à droite.
    pub side: f64,
    /// En haut.
    pub top: f64,
    /// En bas.
    pub bottom: f64,
}

/// Un schéma ouvert : le document, sa scène, la vue et l'équipement choisi.
///
/// Toutes les mesures d'écran sont en pixels logiques, depuis le coin en haut à gauche de la zone de dessin.
pub struct Session {
    document: Document,
    scene: Scene,
    index: SpatialIndex,
    /// Noms sans casse ni accents, dans l'ordre des équipements.
    names: Vec<String>,
    view: View,
    size: Point,
    selected: Option<ObjectId>,
}

impl Session {
    /// Ouvre un document à 100 %, coin du plan en haut à gauche.
    pub fn new(document: Document) -> Self {
        let scene = kyf_layout::build_scene(&document);
        let index = SpatialIndex::new(&scene);
        let names = document
            .devices()
            .iter()
            .map(|device| fold(&device.name))
            .collect();
        Self {
            document,
            scene,
            index,
            names,
            view: View::default(),
            size: Point::new(1.0, 1.0),
            selected: None,
        }
    }

    /// Le document ouvert.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Sa scène.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// La vue.
    pub fn view(&self) -> View {
        self.view
    }

    /// Change la vue. Un zoom hors bornes est ramené à la borne.
    pub fn set_view(&mut self, view: View) {
        self.view = View {
            zoom: clamp_zoom(view.zoom),
            origin: view.origin,
        };
    }

    /// Donne la taille de la zone de dessin. Rend vrai si elle a changé.
    pub fn resize(&mut self, width: f64, height: f64) -> bool {
        let size = Point::new(width.max(1.0), height.max(1.0));
        std::mem::replace(&mut self.size, size) != size
    }

    /// Déplace le plan de `dx`, `dy` pixels d'écran.
    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        self.view.origin.x -= dx / self.view.zoom;
        self.view.origin.y -= dy / self.view.zoom;
    }

    /// Change le zoom sans que le point du plan placé sous `anchor` bouge.
    pub fn zoom_to(&mut self, zoom: f64, anchor: Point) {
        let fixed = self.view.to_plan(anchor);
        self.view.zoom = clamp_zoom(zoom);
        self.view.origin = Point::new(
            fixed.x - anchor.x / self.view.zoom,
            fixed.y - anchor.y / self.view.zoom,
        );
    }

    /// Multiplie le zoom par `factor` autour de `anchor`.
    pub fn zoom_by(&mut self, factor: f64, anchor: Point) {
        self.zoom_to(self.view.zoom * factor, anchor);
    }

    /// Passe au cran suivant ou précédent, autour du centre de l'écran.
    pub fn zoom_step(&mut self, closer: bool) {
        let zoom = self.view.zoom;
        // Un écart infime ne compte pas : sinon le bouton semblerait sans effet.
        let next = if closer {
            ZOOM_STEPS.iter().find(|step| **step > zoom * 1.001)
        } else {
            ZOOM_STEPS.iter().rev().find(|step| **step < zoom * 0.999)
        };
        if let Some(next) = next {
            self.zoom_to(*next, self.middle());
        }
    }

    /// Revient à 100 % autour du centre de l'écran.
    pub fn zoom_reset(&mut self) {
        self.zoom_to(1.0, self.middle());
    }

    /// Montre tout le plan entre les barres, noms compris, sans dépasser 100 %.
    pub fn fit(&mut self, insets: Insets) {
        self.view = View::default();
        let width = (self.size.x - 2.0 * insets.side).max(1.0);
        let height = (self.size.y - insets.top - insets.bottom).max(1.0);
        // Un nom ne rétrécit pas sous 12 pixels : la bonne taille s'approche en quelques passages.
        for _ in 0..8 {
            let Some(place) = self.scene.on_screen(&self.view) else {
                return;
            };
            let share = (width / place.width()).min(height / place.height());
            if share >= 0.9999 || self.view.zoom <= MIN_ZOOM {
                break;
            }
            self.view.zoom = clamp_zoom(self.view.zoom * share);
        }
        if let Some(place) = self.scene.on_screen(&self.view) {
            self.look_at(
                self.view.to_plan(place.center()),
                Point::new(self.size.x / 2.0, insets.top + height / 2.0),
            );
        }
    }

    /// Les éléments qui touchent l'écran, du fond vers l'avant. `margin` élargit la zone, en pixels d'écran.
    pub fn visible(&self, margin: f64) -> impl Iterator<Item = &Item> {
        let view = self.view;
        let screen = Rect::from_points(Point::default(), self.size).expand(margin);
        let area = Rect::from_points(view.to_plan(screen.min), view.to_plan(screen.max));
        self.index
            .candidates(&area.expand(MIN_STROKE / view.zoom))
            .filter_map(|rank| self.scene.items.get(rank))
            .filter(move |item| {
                item.on_screen(&view)
                    .is_some_and(|place| place.intersects(&screen))
            })
    }

    /// L'équipement placé sous un point de l'écran : celui dont le dessin ou le nom contient le point, le plus en
    /// avant d'abord, sinon celui dont le centre est le plus proche, dans une cible de 16 pixels.
    pub fn device_at(&self, point: Point) -> Option<&Device> {
        let area = Rect::square(self.view.to_plan(point), MIN_TARGET / self.view.zoom);
        let mut inside = None;
        let mut nearest: Option<(f64, &Item)> = None;
        for rank in self.index.candidates(&area) {
            let Some(item) = self.scene.items.get(rank) else {
                continue;
            };
            let Some(place) = item.on_screen(&self.view) else {
                continue;
            };
            match &item.shape {
                Shape::Line { .. } => {}
                Shape::Icon { .. } | Shape::Label { .. } if place.contains(point) => inside = Some(item),
                Shape::Icon { .. } if Rect::square(place.center(), MIN_TARGET).contains(point) => {
                    let center = place.center();
                    let gap = (center.x - point.x).hypot(center.y - point.y);
                    if nearest.is_none_or(|(best, _)| gap < best) {
                        nearest = Some((gap, item));
                    }
                }
                Shape::Icon { .. } | Shape::Label { .. } => {}
            }
        }
        inside
            .or(nearest.map(|(_, item)| item))
            .and_then(|item| self.document.device(&ObjectId::new(&item.object)))
    }

    /// L'équipement choisi.
    pub fn selected(&self) -> Option<&Device> {
        self.selected.as_ref().and_then(|id| self.document.device(id))
    }

    /// Choisit un équipement, ou aucun.
    pub fn select(&mut self, id: Option<ObjectId>) {
        self.selected = id;
    }

    /// Choisit l'équipement placé sous un point de l'écran, ou aucun si le point est vide.
    pub fn select_at(&mut self, point: Point) {
        self.selected = self.device_at(point).map(|device| device.id.clone());
    }

    /// Choisit un équipement et l'amène au centre. Un zoom trop faible pour lire son nom remonte à 100 %.
    pub fn reveal(&mut self, id: &ObjectId) {
        let Some(position) = self.document.device(id).map(|device| device.position) else {
            return;
        };
        if self.view.zoom < kyf_scene::NAMES_FROM {
            self.view.zoom = 1.0;
        }
        self.look_at(Point::new(position.x, position.y), self.middle());
        self.selected = Some(id.clone());
    }

    /// Cherche des équipements par leur nom, sans tenir compte de la casse ni des accents.
    /// Les noms qui commencent par le texte passent devant.
    pub fn search(&self, text: &str, limit: usize) -> Vec<&Device> {
        let wanted = fold(text.trim());
        if wanted.is_empty() {
            return Vec::new();
        }
        let found = |start: bool| {
            let wanted = &wanted;
            self.names
                .iter()
                .zip(self.document.devices())
                .filter(move |(name, _)| {
                    name.starts_with(wanted.as_str()) == start && name.contains(wanted.as_str())
                })
                .map(|(_, device)| device)
        };
        found(true).chain(found(false)).take(limit).collect()
    }

    fn middle(&self) -> Point {
        Point::new(self.size.x / 2.0, self.size.y / 2.0)
    }

    /// Place un point du plan sous un point de l'écran.
    fn look_at(&mut self, plan: Point, screen: Point) {
        self.view.origin = Point::new(
            plan.x - screen.x / self.view.zoom,
            plan.y - screen.y / self.view.zoom,
        );
    }
}

fn clamp_zoom(zoom: f64) -> f64 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    }
}

/// Met un texte en minuscules, sans accents. Couvre les lettres latines d'Europe de l'Ouest.
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        match letter {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            // Les accents écrits à part, comme les rendent certains systèmes.
            '\u{300}'..='\u{36f}' => {}
            _ => out.push(letter),
        }
    }
    out
}

/// Une grille posée sur le plan : chaque case connaît les éléments qui la touchent.
struct SpatialIndex {
    origin: Point,
    cell: f64,
    columns: usize,
    rows: usize,
    cells: Vec<Vec<usize>>,
    len: usize,
}

impl SpatialIndex {
    /// Plus petit côté d'une case, dans l'unité du plan.
    const CELL: f64 = 256.0;
    /// Au plus tant de cases dans un sens.
    const MOST: f64 = 128.0;

    fn new(scene: &Scene) -> Self {
        let bounds = scene
            .bounds()
            .unwrap_or(Rect::from_points(Point::default(), Point::default()));
        let cell = Self::CELL.max(bounds.width().max(bounds.height()) / Self::MOST);
        let count = |length: f64| (length / cell) as usize + 1;
        let (columns, rows) = (count(bounds.width()), count(bounds.height()));
        let mut index = Self {
            origin: bounds.min,
            cell,
            columns,
            rows,
            cells: vec![Vec::new(); columns * rows],
            len: scene.items.len(),
        };
        for (rank, item) in scene.items.iter().enumerate() {
            match &item.shape {
                // Un long câble en biais a un grand rectangle presque vide : on suit le câble, case après case.
                Shape::Line { points, stroke } => {
                    for ends in points.windows(2) {
                        if let [a, b] = ends {
                            index.insert_line(rank, *a, *b, stroke.width);
                        }
                    }
                }
                Shape::Icon { .. } | Shape::Label { .. } => {
                    for slot in index.slots(&item.reach()) {
                        index.insert(rank, slot);
                    }
                }
            }
        }
        index
    }

    fn insert(&mut self, rank: usize, slot: usize) {
        if let Some(cell) = self.cells.get_mut(slot)
            && cell.last() != Some(&rank)
        {
            cell.push(rank);
        }
    }

    /// Range un trait dans les seules cases qu'il traverse : dans chaque rangée, elles se suivent.
    fn insert_line(&mut self, rank: usize, a: Point, b: Point, margin: f64) {
        let along = Point::new(b.x - a.x, b.y - a.y);
        for row in self.rows(a.y.min(b.y) - margin, a.y.max(b.y) + margin) {
            let top = self.origin.y + row as f64 * self.cell;
            // La part du trait qui passe dans la rangée, marge comprise.
            let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
            if along.y != 0.0 {
                let (t1, t2) = (
                    (top - margin - a.y) / along.y,
                    (top + self.cell + margin - a.y) / along.y,
                );
                enter = enter.max(t1.min(t2));
                leave = leave.min(t1.max(t2));
            }
            if enter > leave {
                continue;
            }
            let (x1, x2) = (a.x + along.x * enter, a.x + along.x * leave);
            for column in self.columns(x1.min(x2) - margin, x1.max(x2) + margin) {
                self.insert(rank, row * self.columns + column);
            }
        }
    }

    /// Les colonnes entre deux abscisses. Ce qui dépasse du plan compte dans celle du bord.
    fn columns(&self, low: f64, high: f64) -> RangeInclusive<usize> {
        self.range(low - self.origin.x, high - self.origin.x, self.columns)
    }

    /// Les rangées entre deux hauteurs.
    fn rows(&self, low: f64, high: f64) -> RangeInclusive<usize> {
        self.range(low - self.origin.y, high - self.origin.y, self.rows)
    }

    fn range(&self, low: f64, high: f64, count: usize) -> RangeInclusive<usize> {
        let place = |value: f64| ((value / self.cell).max(0.0) as usize).min(count - 1);
        place(low)..=place(high)
    }

    /// Les cases qui touchent une zone.
    fn slots(&self, area: &Rect) -> impl Iterator<Item = usize> + use<> {
        let across = self.columns(area.min.x, area.max.x);
        let columns = self.columns;
        self.rows(area.min.y, area.max.y)
            .flat_map(move |row| across.clone().map(move |column| row * columns + column))
    }

    /// Les rangs des éléments des cases touchées, sans doublon et dans l'ordre du dessin.
    fn candidates(&self, area: &Rect) -> impl Iterator<Item = usize> + use<> {
        // Un bit par élément : l'ordre et l'unicité viennent sans tri.
        let mut marks = vec![0_u64; self.len.div_ceil(64)];
        for rank in self.slots(area).filter_map(|slot| self.cells.get(slot)).flatten() {
            if let Some(word) = marks.get_mut(rank / 64) {
                *word |= 1 << (rank % 64);
            }
        }
        marks.into_iter().enumerate().flat_map(|(place, mut word)| {
            std::iter::from_fn(move || {
                (word != 0).then(|| {
                    let bit = word.trailing_zeros() as usize;
                    word &= word - 1;
                    place * 64 + bit
                })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{Link, Medium, Position};

    fn device(id: &str, name: &str, x: f64, y: f64) -> Device {
        Device {
            id: ObjectId::new(id),
            kind: "switch".into(),
            name: name.to_owned(),
            position: Position { x, y },
        }
    }

    fn session() -> Session {
        let devices = vec![
            device("a", "Borne-Étage1", 0.0, 0.0),
            device("b", "SW-Etage1", 1000.0, 0.0),
            device("c", "Étage 2", 1000.0, 1000.0),
        ];
        let links = vec![Link {
            id: ObjectId::new("ac"),
            a: ObjectId::new("a"),
            b: ObjectId::new("c"),
            medium: Medium::Fiber,
        }];
        let mut session = Session::new(Document::new("Essai", devices, links).unwrap());
        session.resize(800.0, 600.0);
        session
    }

    /// Vrai si le segment `a`-`b` touche le rectangle.
    fn crosses(a: Point, b: Point, area: &Rect) -> bool {
        let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
        for (start, step, low, high) in [
            (a.x, b.x - a.x, area.min.x, area.max.x),
            (a.y, b.y - a.y, area.min.y, area.max.y),
        ] {
            if step == 0.0 {
                if start < low || start > high {
                    return false;
                }
            } else {
                let (t1, t2) = ((low - start) / step, (high - start) / step);
                enter = enter.max(t1.min(t2));
                leave = leave.min(t1.max(t2));
            }
        }
        enter <= leave
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
    }

    #[test]
    fn le_point_sous_le_pointeur_ne_bouge_pas_au_zoom() {
        let mut session = session();
        session.pan_by(-37.0, 12.0);
        let pointer = Point::new(610.0, 95.0);
        let before = session.view().to_plan(pointer);
        for factor in [1.3, 0.2, 100.0, 0.001] {
            session.zoom_by(factor, pointer);
            assert!(close(session.view().to_plan(pointer), before));
        }
        assert_eq!(session.view().zoom, MIN_ZOOM);
        session.zoom_by(f64::NAN, pointer);
        assert_eq!(session.view().zoom, 1.0);
    }

    #[test]
    fn les_crans_de_zoom_s_arretent_aux_bornes() {
        let mut session = session();
        session.zoom_step(true);
        assert_eq!(session.view().zoom, 1.25);
        for _ in 0..20 {
            session.zoom_step(true);
        }
        assert_eq!(session.view().zoom, MAX_ZOOM);
        for _ in 0..20 {
            session.zoom_step(false);
        }
        assert_eq!(session.view().zoom, MIN_ZOOM);
    }

    #[test]
    fn tout_cadrer_montre_tout_entre_les_barres() {
        let mut session = session();
        let insets = Insets {
            side: 20.0,
            top: 60.0,
            bottom: 70.0,
        };
        session.fit(insets);
        let bounds = session.scene().bounds().unwrap();
        let (min, max) = (
            session.view().to_screen(bounds.min),
            session.view().to_screen(bounds.max),
        );
        assert!(min.x >= 19.9 && min.y >= 59.9 && max.x <= 780.1 && max.y <= 530.1);
    }

    #[test]
    fn un_document_vide_se_cadre_sans_erreur() {
        let mut session = Session::new(Document::default());
        session.fit(Insets::default());
        assert_eq!(session.view(), View::default());
        assert_eq!(session.visible(0.0).count(), 0);
        assert!(session.device_at(Point::default()).is_none());
    }

    #[test]
    fn la_recherche_ignore_la_casse_et_les_accents() {
        let session = session();
        let names = |text: &str| {
            session
                .search(text, 8)
                .iter()
                .map(|device| device.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("etage"), ["Étage 2", "Borne-Étage1", "SW-Etage1"]);
        assert_eq!(names("ÉTAGE1"), ["Borne-Étage1", "SW-Etage1"]);
        assert_eq!(names("e\u{301}tage 2"), ["Étage 2"]);
        assert!(names("  ").is_empty());
        assert_eq!(session.search("etage", 1).len(), 1);
        assert_eq!(fold("Œuvre Ça ÿ"), "oeuvre ca y");
    }

    #[test]
    fn un_clic_choisit_puis_deselectionne() {
        let mut session = session();
        session.select_at(Point::new(5.0, 5.0));
        assert_eq!(session.selected().unwrap().id, ObjectId::new("a"));
        session.select_at(Point::new(400.0, 300.0));
        assert!(session.selected().is_none());
        // De très loin, la cible garde 16 pixels.
        session.zoom_to(MIN_ZOOM, Point::default());
        assert!(session.device_at(Point::new(6.0, 6.0)).is_some());
    }

    #[test]
    fn montrer_un_equipement_le_centre_et_le_choisit() {
        let mut session = session();
        session.zoom_to(0.1, Point::default());
        session.reveal(&ObjectId::new("c"));
        assert_eq!(session.view().zoom, 1.0);
        assert!(close(
            session.view().to_screen(Point::new(1000.0, 1000.0)),
            Point::new(400.0, 300.0)
        ));
        assert_eq!(session.selected().unwrap().name, "Étage 2");
    }

    #[test]
    fn l_index_rend_les_memes_elements_qu_un_parcours_complet() {
        let mut session = Session::new(crate::samples::generated(500).unwrap());
        session.resize(900.0, 700.0);
        for (zoom, x, y) in [
            (0.05, 0.0, 0.0),
            (0.37, 900.0, 500.0),
            (0.7, 450.0, 200.0),
            (4.0, 2500.0, 1500.0),
        ] {
            let view = View {
                zoom,
                origin: Point::new(x, y),
            };
            session.set_view(view);
            let area = view.visible(900.0, 700.0);
            let screen = Rect::from_points(Point::default(), Point::new(900.0, 700.0));
            // Un câble dont seul le rectangle touche l'écran peut être rendu ou non : il ne se voit pas.
            let shown = |item: &&Item| match &item.shape {
                Shape::Line { points, .. } => crosses(points[0], points[1], &area),
                _ => item
                    .on_screen(&view)
                    .is_some_and(|place| place.intersects(&screen)),
            };
            let expected: Vec<&Item> = session.scene().items.iter().filter(shown).collect();
            let found: Vec<&Item> = session.visible(0.0).filter(shown).collect();
            assert!(!expected.is_empty());
            assert!(
                found == expected,
                "à {zoom} : {} au lieu de {}",
                found.len(),
                expected.len()
            );
        }
    }

    const BARS: Insets = Insets {
        side: 24.0,
        top: 64.0,
        bottom: 64.0,
    };

    #[test]
    fn tout_voir_tient_entre_les_barres_meme_dans_la_plus_petite_fenetre() {
        for document in [
            crate::samples::siege().unwrap(),
            crate::samples::generated(50).unwrap(),
            crate::samples::generated(2000).unwrap(),
        ] {
            for (width, height) in [(470.0, 540.0), (1280.0, 800.0)] {
                let mut session = Session::new(document.clone());
                session.resize(width, height);
                session.fit(BARS);
                let inside = Rect::from_points(
                    Point::new(BARS.side - 0.1, BARS.top - 0.1),
                    Point::new(width - BARS.side + 0.1, height - BARS.bottom + 0.1),
                );
                let view = session.view();
                let out = session
                    .document()
                    .devices()
                    .iter()
                    .map(|device| Rect::square(Point::new(device.position.x, device.position.y), 64.0))
                    .filter(|place| {
                        !inside.contains(view.to_screen(place.min))
                            || !inside.contains(view.to_screen(place.max))
                    })
                    .count();
                assert_eq!(out, 0, "{} à {width} x {height}", session.document().title());
            }
        }
    }

    #[test]
    fn de_loin_un_clic_choisit_l_equipement_vise() {
        let mut session = Session::new(crate::samples::generated(2000).unwrap());
        session.resize(1280.0, 800.0);
        for zoom in [0.05, 0.02] {
            session.zoom_to(zoom, Point::default());
            // Le milieu du dessin et ses quatre coins.
            for (dx, dy) in [
                (0.0, 0.0),
                (-31.0, -31.0),
                (31.0, -31.0),
                (-31.0, 31.0),
                (31.0, 31.0),
            ] {
                let wrong = session
                    .document()
                    .devices()
                    .iter()
                    .filter(|device| {
                        let aimed = Point::new(device.position.x + dx, device.position.y + dy);
                        session
                            .device_at(session.view().to_screen(aimed))
                            .is_none_or(|found| found.id != device.id)
                    })
                    .count();
                assert_eq!(wrong, 0, "à {zoom}, décalé de {dx} et {dy}");
            }
        }
        // Entre deux équipements, le plus proche l'emporte, dans la limite de la cible.
        let devices = vec![device("a", "", 0.0, 0.0), device("b", "", 200.0, 0.0)];
        let mut session = Session::new(Document::new("Deux", devices, Vec::new()).unwrap());
        session.zoom_to(0.05, Point::default());
        let at = |x: f64| {
            session
                .device_at(Point::new(x, 0.0))
                .map(|device| device.id.clone())
        };
        assert_eq!(at(4.0), Some(ObjectId::new("a")));
        assert_eq!(at(6.0), Some(ObjectId::new("b")));
        assert_eq!(at(19.0), None);
    }

    #[test]
    fn un_nom_se_clique_et_se_garde_sur_toute_sa_place_a_l_ecran() {
        let devices = vec![device("a", "Commutateur-du-batiment-principal-1", 0.0, 0.0)];
        let mut session = Session::new(Document::new("Essai", devices, Vec::new()).unwrap());
        session.resize(800.0, 600.0);
        session.zoom_to(0.4, Point::default());
        // À 40 %, le nom est écrit en 12 pixels : il descend à 16,8 pixels sous son haut, à 13,6 du centre.
        let low = Point::new(0.0, 34.0 * 0.4 + 16.0);
        assert!(session.device_at(low).is_some());
        // Le dessin est à gauche de l'écran, la fin du nom y est encore.
        session.pan_by(-60.0, 100.0);
        assert!(session.device_at(Point::new(30.0, 120.0)).is_some());
        assert_eq!(session.visible(0.0).count(), 1);
    }

    #[test]
    fn vingt_mille_cables_en_travers_s_ouvrent_vite() {
        let devices = (0..400)
            .map(|rank| {
                let (x, y) = if rank < 200 {
                    (0.0, f64::from(rank) * 200.0)
                } else {
                    (40_000.0, f64::from(399 - rank) * 200.0)
                };
                device(&format!("d{rank}"), "PC", x, y)
            })
            .collect();
        let links = (0..20_000)
            .map(|rank| Link {
                id: ObjectId::new(format!("l{rank}")),
                a: ObjectId::new(format!("d{}", rank % 200)),
                b: ObjectId::new(format!("d{}", 200 + (rank * 7 + rank / 200) % 200)),
                medium: Medium::Copper,
            })
            .collect();
        let document = Document::new("Travers", devices, links).unwrap();
        let start = std::time::Instant::now();
        let session = Session::new(document);
        let spent = start.elapsed();
        println!("ouverture : {spent:.1?}");
        assert_eq!(session.scene().items.len(), 20_800);
        // Large : même sans optimisation, sur une machine lente.
        assert!(spent.as_secs_f64() < 3.0, "{spent:.1?}");
    }
}
