//! Des objets rangés par cases : on ne compare qu'aux voisins.

use kyf_scene::{Point, Rect};

/// Côté d'une case, au moins.
const CELL: f64 = 120.0;

/// Une grille posée sur tout le plan. Chaque objet est un numéro.
pub struct Grid {
    origin: Point,
    cell: f64,
    columns: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
    /// Le dernier passage qui a rendu chaque objet : aucun ne sort deux fois.
    seen: Vec<u32>,
    pass: u32,
    /// Places prises dans les cases : c'est elles qui occupent la mémoire.
    entries: usize,
    /// Depuis [`Grid::mark`], combien d'objets il y avait, et la case de chaque place prise.
    trail: Option<(usize, Vec<u32>)>,
}

impl Grid {
    /// `per_side` : cases par côté, au plus. Un plan immense a de plus grandes cases, jamais davantage.
    pub fn new(area: &Rect, per_side: f64) -> Self {
        let cell = CELL.max(area.width().max(area.height()) / per_side);
        let origin = Point::new(
            (area.min.x / cell).floor() * cell,
            (area.min.y / cell).floor() * cell,
        );
        let columns = ((area.max.x - origin.x) / cell) as usize + 1;
        let rows = ((area.max.y - origin.y) / cell) as usize + 1;
        Self {
            origin,
            cell,
            columns,
            rows,
            cells: vec![Vec::new(); columns * rows],
            seen: Vec::new(),
            pass: 0,
            entries: 0,
            trail: None,
        }
    }

    /// Retient ce qui est rangé : [`Grid::rewind`] y revient.
    pub fn mark(&mut self) {
        self.trail = Some((self.seen.len(), Vec::new()));
    }

    /// Ôte tout ce qui a été rangé depuis [`Grid::mark`]. Il ne coûte que ce qu'il ôte.
    pub fn rewind(&mut self) {
        let Some((count, trail)) = &mut self.trail else {
            return;
        };
        self.entries -= trail.len();
        // Le dernier rangé est au bout de sa case.
        for cell in trail.drain(..) {
            self.cells[cell as usize].pop();
        }
        self.seen.truncate(*count);
        // Un geste dure : les passages ne doivent pas déborder.
        if self.pass > u32::MAX / 2 {
            self.seen.fill(0);
            self.pass = 0;
        }
    }

    /// Range tous ces segments, élargis de `margin`, dans l'ordre. S'il y faut plus de `most` places, les cases sont quatre
    /// fois plus grandes, jusqu'à presque une seule : la grille reste juste, elle écarte seulement moins d'objets.
    pub fn of_lines(
        area: &Rect,
        mut per_side: f64,
        lines: impl Iterator<Item = (Point, Point)> + Clone,
        margin: f64,
        most: usize,
    ) -> Self {
        loop {
            let mut grid = Self::new(area, per_side);
            grid.seen.reserve_exact(lines.size_hint().0);
            let last = per_side <= 1.0;
            let fits = lines.clone().all(|(a, b)| {
                grid.add_line(a, b, margin);
                last || grid.entries <= most
            });
            if fits {
                return grid;
            }
            per_side /= 4.0;
        }
    }

    /// Les cases d'une zone : colonnes, puis lignes. Ce qui dépasse du plan est ramené à son bord.
    fn range(&self, zone: &Rect) -> [usize; 4] {
        let at = |length: f64, count: usize| ((length / self.cell) as usize).min(count - 1);
        [
            at(zone.min.x - self.origin.x, self.columns),
            at(zone.max.x - self.origin.x, self.columns),
            at(zone.min.y - self.origin.y, self.rows),
            at(zone.max.y - self.origin.y, self.rows),
        ]
    }

    /// Places prises dans les cases.
    pub fn entries(&self) -> usize {
        self.entries
    }

    /// Oublie tous les objets.
    pub fn clear(&mut self) {
        self.cells.iter_mut().for_each(Vec::clear);
        self.seen.clear();
        self.pass = 0;
        self.entries = 0;
        self.trail = None;
    }

    /// Range un rectangle ; le premier objet a le numéro 0.
    pub fn add(&mut self, zone: &Rect) {
        self.add_by_column(zone, |_, _| (zone.min.y, zone.max.y));
    }

    /// Range un segment, élargi de `margin`. S'il est en biais, seules les cases qu'il traverse le retiennent.
    pub fn add_line(&mut self, a: Point, b: Point, margin: f64) {
        let zone = Rect::from_points(a, b).expand(margin);
        if a.x == b.x || a.y == b.y {
            self.add(&zone);
            return;
        }
        let slope = (b.y - a.y) / (b.x - a.x);
        let height = |x: f64| a.y + (x.clamp(a.x.min(b.x), a.x.max(b.x)) - a.x) * slope;
        self.add_by_column(&zone, |left, right| {
            // Un point de plus de chaque côté : un croisement au bord d'une case n'est pas perdu.
            let (enter, leave) = (height(left - 1.0), height(right + 1.0));
            (enter.min(leave) - 1.0, enter.max(leave) + 1.0)
        });
    }

    /// `heights` rend les hauteurs occupées entre deux abscisses. Les colonnes du bord vont jusqu'à l'infini.
    fn add_by_column(&mut self, zone: &Rect, heights: impl Fn(f64, f64) -> (f64, f64)) {
        let object = self.seen.len() as u32;
        self.seen.push(0);
        let [first, last, ..] = self.range(zone);
        for column in first..=last {
            let edge = |column: usize| self.origin.x + column as f64 * self.cell;
            let left = if column == 0 {
                f64::NEG_INFINITY
            } else {
                edge(column)
            };
            let right = if column + 1 == self.columns {
                f64::INFINITY
            } else {
                edge(column + 1)
            };
            let (low, high) = heights(left, right);
            let place = Rect::from_points(Point::new(zone.min.x, low), Point::new(zone.max.x, high));
            let [_, _, top, bottom] = self.range(&place);
            self.entries += bottom - top + 1;
            let cells = column * self.rows + top..=column * self.rows + bottom;
            if let Some((_, trail)) = &mut self.trail {
                trail.extend(cells.clone().map(|cell| cell as u32));
            }
            for cell in &mut self.cells[cells] {
                cell.push(object);
            }
        }
    }

    /// Rend une fois chaque objet dont une case touche la zone. `found` rend `false` pour s'arrêter.
    /// Le résultat est le travail fait : le nombre de cases et d'objets lus.
    pub fn visit(&mut self, zone: &Rect, mut found: impl FnMut(usize) -> bool) -> usize {
        self.pass += 1;
        let mut work = 0;
        let [left, right, top, bottom] = self.range(zone);
        for column in left..=right {
            for cell in &self.cells[column * self.rows + top..=column * self.rows + bottom] {
                work += 1;
                for object in cell {
                    work += 1;
                    let object = *object as usize;
                    if self.seen[object] != self.pass {
                        self.seen[object] = self.pass;
                        if !found(object) {
                            return work;
                        }
                    }
                }
            }
        }
        work
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_objet_de_plusieurs_cases_ne_sort_qu_une_fois() {
        let area = Rect::from_points(Point::new(-500.0, -500.0), Point::new(500.0, 500.0));
        let mut grid = Grid::new(&area, 512.0);
        let long = Rect::from_points(Point::new(-400.0, 0.0), Point::new(400.0, 5.0));
        grid.add(&long);
        grid.add(&Rect::square(Point::new(495.0, 495.0), 10.0));
        let mut all = |zone: &Rect| {
            let mut found = Vec::new();
            grid.visit(zone, |object| {
                found.push(object);
                true
            });
            found
        };
        assert_eq!(all(&area), [0, 1]);
        assert_eq!(all(&Rect::square(Point::new(-390.0, 0.0), 10.0)), [0]);
        // Hors du plan, la grille répond quand même.
        assert_eq!(all(&Rect::square(Point::new(1e12, 1e12), 10.0)), [1]);
    }

    #[test]
    fn revenir_a_une_marque_ote_ce_qui_a_suivi() {
        let area = Rect::from_points(Point::new(0.0, 0.0), Point::new(1190.0, 1190.0));
        let mut grid = Grid::new(&area, 512.0);
        grid.add(&Rect::square(Point::new(300.0, 300.0), 400.0));
        let cells = grid.cells.clone();
        grid.mark();
        for _ in 0..3 {
            grid.add_line(Point::new(0.0, 0.0), Point::new(1190.0, 700.0), 40.0);
            grid.add(&Rect::square(Point::new(300.0, 300.0), 900.0));
            grid.rewind();
            assert_eq!(grid.cells, cells);
            assert_eq!(grid.entries, cells.iter().map(Vec::len).sum::<usize>());
        }
    }

    #[test]
    fn un_segment_en_biais_n_est_que_dans_les_cases_qu_il_traverse() {
        let area = Rect::from_points(Point::new(0.0, 0.0), Point::new(1190.0, 1190.0));
        let mut grid = Grid::new(&area, 512.0);
        grid.add_line(Point::new(0.0, 0.0), Point::new(1190.0, 1190.0), 40.0);
        assert!(grid.cells.iter().filter(|cell| !cell.is_empty()).count() < 32);
        for place in [5.0, 595.0, 1185.0] {
            let mut found = 0;
            grid.visit(&Rect::square(Point::new(place, place), 2.0), |_| {
                found += 1;
                true
            });
            assert_eq!(found, 1, "{place}");
        }
    }

    #[test]
    fn une_grille_trop_lourde_prend_de_plus_grandes_cases_et_reste_juste() {
        let area = Rect::from_points(Point::new(-5_000.0, -3_000.0), Point::new(9_000.0, 7_000.0));
        // Un éventail : chaque segment traverse tout le plan.
        let lines: Vec<(Point, Point)> = (0..300)
            .map(|rank| {
                let place = f64::from(rank) * 40.0;
                (
                    Point::new(-5_000.0, place - 3_000.0),
                    Point::new(9_000.0, 7_000.0 - place),
                )
            })
            .collect();
        let build = |most: usize| Grid::of_lines(&area, 256.0, lines.iter().copied(), 6.0, most);
        let mut fine = build(usize::MAX);
        let zone = Rect::square(Point::new(1_000.0, 1_500.0), 200.0);
        let found = |grid: &mut Grid| {
            let mut found = Vec::new();
            grid.visit(&zone, |object| {
                found.push(object);
                true
            });
            found.sort_unstable();
            found
        };
        let expected = found(&mut fine);
        assert!(!expected.is_empty() && fine.entries() > 20_000);
        for most in [20_000, 5_000, 1] {
            let mut grid = build(most);
            assert!(grid.cells.len() < fine.cells.len());
            assert!(
                grid.entries() <= most.max(4 * lines.len()),
                "{most} : {}",
                grid.entries()
            );
            let found = found(&mut grid);
            assert!(expected.iter().all(|line| found.contains(line)), "{most}");
        }
    }

    #[test]
    fn un_plan_immense_n_a_pas_plus_de_cases() {
        let area = Rect::from_points(Point::new(-1e5, 0.0), Point::new(1e5, 10.0));
        assert!(Grid::new(&area, 128.0).cells.len() <= 130);
    }
}
