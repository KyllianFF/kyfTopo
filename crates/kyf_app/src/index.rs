//! L'index d'une scène : quels éléments sont dans une zone, sans tous les lire.

use kyf_scene::path::{Leg, Path};
use kyf_scene::{Point, Rect, Scene, Shape};
use std::ops::RangeInclusive;

/// Une grille posée sur le plan : chaque case connaît les éléments qui la touchent.
pub(crate) struct SpatialIndex {
    origin: Point,
    cell: f64,
    columns: usize,
    rows: usize,
    /// Dans chaque case, les rangs de ses éléments.
    cells: Vec<Vec<u32>>,
    len: usize,
    /// Cases encore permises à la construction.
    left: usize,
    /// Les cadres des zones et des notes. Un seul peut couvrir tout le plan : dans les cases, ils en rempliraient des milliers.
    areas: Vec<(u32, Rect)>,
}

impl SpatialIndex {
    /// Plus petit côté d'une case, dans l'unité du plan.
    const CELL: f64 = 256.0;
    /// Au plus tant de cases dans un sens.
    const MOST: u32 = 128;
    /// Places à remplir, au plus. Un réseau inventé de 2 000 équipements en demande environ quatre cents fois moins.
    const MAX_WORK: usize = 16_000_000;

    pub(crate) fn new(scene: &Scene) -> Self {
        Self::with_work(scene, Self::MAX_WORK)
    }

    /// `work` : places à remplir, au plus. S'il en faut davantage, les cases sont plus grandes, jusqu'à une seule :
    /// l'index reste juste, il écarte seulement moins d'éléments.
    fn with_work(scene: &Scene, work: usize) -> Self {
        let bounds = scene
            .bounds()
            .unwrap_or(Rect::from_points(Point::default(), Point::default()));
        let mut most = Self::MOST;
        while most > 1 {
            if let Some(index) = Self::build(scene, &bounds, most, work) {
                return index;
            }
            most /= 4;
        }
        // Une seule case, qui a tout.
        Self {
            origin: bounds.min,
            cell: f64::MAX,
            columns: 1,
            rows: 1,
            cells: vec![(0..scene.items.len()).map(|rank| rank as u32).collect()],
            len: scene.items.len(),
            left: 0,
            areas: Vec::new(),
        }
    }

    /// `None` si `work` ne suffit pas.
    fn build(scene: &Scene, bounds: &Rect, most: u32, work: usize) -> Option<Self> {
        let cell = Self::CELL.max(bounds.width().max(bounds.height()) / f64::from(most));
        let count = |length: f64| (length / cell) as usize + 1;
        let (columns, rows) = (count(bounds.width()), count(bounds.height()));
        let mut index = Self {
            origin: bounds.min,
            cell,
            columns,
            rows,
            cells: vec![Vec::new(); columns * rows],
            len: scene.items.len(),
            left: work,
            areas: Vec::new(),
        };
        for (rank, item) in scene.items.iter().enumerate() {
            let rank = rank as u32;
            match &item.shape {
                Shape::Path { path, stroke } => index.insert_path(rank, path, stroke.width),
                Shape::Ring { .. }
                | Shape::Icon { .. }
                | Shape::Label { .. }
                | Shape::Exit(_)
                | Shape::Title(_) => {
                    index.insert_rect(rank, &item.reach());
                }
                Shape::Area(_) | Shape::Note(_) => index.areas.push((rank, item.bounds)),
            }
            if index.left == 0 {
                return None;
            }
        }
        Some(index)
    }

    /// Un long câble en biais a un grand rectangle presque vide : on suit le câble, étape après étape. Une courbe ne
    /// sort jamais du rectangle de ses deux bouts et des points qui la tirent.
    fn insert_path(&mut self, rank: u32, path: &Path, margin: f64) {
        let mut before = path.start();
        self.insert_line(rank, before, before, margin);
        for leg in path.legs() {
            let (place, end) = match *leg {
                Leg::Line(end) => {
                    self.insert_line(rank, before, end, margin);
                    before = end;
                    continue;
                }
                Leg::Corner { start, corner, end } => {
                    self.insert_line(rank, before, start, margin);
                    (
                        Rect::from_points(start, end).union(&Rect::from_points(corner, corner)),
                        end,
                    )
                }
                Leg::Bridge { center, radius } => (Rect::square(center, 2.0 * radius), before),
                Leg::Curve { from, to, end } => (
                    Rect::from_points(before, end).union(&Rect::from_points(from, to)),
                    end,
                ),
            };
            self.insert_rect(rank, &place.expand(margin));
            before = end;
            if self.left == 0 {
                return;
            }
        }
    }

    fn insert_rect(&mut self, rank: u32, place: &Rect) {
        for slot in self.slots(place) {
            self.insert(rank, slot);
        }
    }

    fn insert(&mut self, rank: u32, slot: usize) {
        self.left = self.left.saturating_sub(1);
        if let Some(cell) = self.cells.get_mut(slot)
            && cell.last() != Some(&rank)
        {
            cell.push(rank);
        }
    }

    /// Range un trait dans les seules cases qu'il traverse : dans chaque rangée, elles se suivent.
    fn insert_line(&mut self, rank: u32, a: Point, b: Point, margin: f64) {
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
    pub(crate) fn candidates(&self, area: &Rect) -> impl Iterator<Item = usize> + use<> {
        // Un bit par élément : l'ordre et l'unicité viennent sans tri.
        let mut marks = vec![0_u64; self.len.div_ceil(64)];
        let areas = self.areas.iter().filter(|(_, place)| place.intersects(area));
        let slots = self.slots(area).filter_map(|slot| self.cells.get(slot)).flatten();
        for rank in slots.chain(areas.map(|(rank, _)| rank)) {
            let rank = *rank as usize;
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
    use crate::session::Session;

    #[test]
    fn un_index_trop_lourd_prend_de_plus_grandes_cases_et_reste_juste() {
        let session = Session::new(crate::samples::generated(500).unwrap());
        let scene = session.scene();
        let fine = SpatialIndex::new(scene);
        let place = session.document().devices()[100].position;
        let area = Rect::square(Point::new(place.x, place.y), 300.0);
        let expected: Vec<usize> = fine.candidates(&area).collect();
        assert!(!expected.is_empty());
        for work in [2_000, 1_000, 1] {
            let index = SpatialIndex::with_work(scene, work);
            let stored: usize = index.cells.iter().map(Vec::len).sum();
            assert!(index.cells.len() < fine.cells.len());
            assert!(stored <= work.max(scene.items.len()), "{work} : {stored}");
            let found: Vec<usize> = index.candidates(&area).collect();
            assert!(expected.iter().all(|rank| found.contains(rank)), "{work}");
        }
    }
}
