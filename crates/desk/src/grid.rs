//! Где стоят плитки: сетка на каждом экране.
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub screen: usize,
    pub col: i32,
    pub row: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Место для плиток в пикселях: `x, y, ширина, высота`.
    pub area: (i32, i32, i32, i32),
    pub cell: (i32, i32),
}
impl Screen {
    pub fn cols(&self) -> i32 {
        (self.area.2 / self.cell.0).max(1)
    }
    pub fn rows(&self) -> i32 {
        (self.area.3 / self.cell.1).max(1)
    }
    fn corner(&self, p: Place) -> (i32, i32) {
        (self.area.0 + p.col * self.cell.0, self.area.1 + p.row * self.cell.1)
    }
}

pub struct Grid(pub Vec<Screen>);
impl Grid {
    /// Левый верхний угол ячейки.
    pub fn corner(&self, p: Place) -> (i32, i32) {
        self.0.get(p.screen).map_or((0, 0), |s| s.corner(p))
    }
    pub fn valid(&self, p: Place) -> bool {
        self.0.get(p.screen).is_some_and(|s| (0..s.cols()).contains(&p.col) && (0..s.rows()).contains(&p.row))
    }
    /// Ближайшая ячейка к той, чей угол был бы в этой точке.
    pub fn near(&self, x: i32, y: i32) -> Place {
        let far = |s: &Screen| {
            let (dx, dy) = ((s.area.0 - x).max(x - s.area.0 - s.area.2).max(0) as i64, (s.area.1 - y).max(y - s.area.1 - s.area.3).max(0) as i64);
            dx * dx + dy * dy
        };
        let (n, s) = self.0.iter().enumerate().min_by_key(|(_, s)| far(s)).expect("хотя бы один экран есть");
        let round = |v: i32, c: i32| (v as f32 / c as f32).round() as i32;
        Place { screen: n, col: round(x - s.area.0, s.cell.0).clamp(0, s.cols() - 1), row: round(y - s.area.1, s.cell.1).clamp(0, s.rows() - 1) }
    }
    /// Эта ячейка или ближайшая свободная; на переполненном экране плитки ложатся друг на друга.
    pub fn free(&self, want: Place, taken: &HashSet<Place>) -> Place {
        let want = if self.valid(want) { want } else { Place { screen: want.screen.min(self.0.len() - 1), ..want } };
        let s = &self.0[want.screen];
        let want = Place { col: want.col.clamp(0, s.cols() - 1), row: want.row.clamp(0, s.rows() - 1), ..want };
        let all = (0..s.cols()).flat_map(|col| (0..s.rows()).map(move |row| Place { screen: want.screen, col, row }));
        all.filter(|p| !taken.contains(p)).min_by_key(|p| ((p.col - want.col).pow(2) + (p.row - want.row).pow(2), p.col, p.row)).unwrap_or(want)
    }
    /// Первая свободная сверху вниз и слева направо, как в самой Windows.
    pub fn next(&self, taken: &HashSet<Place>) -> Place {
        for (screen, s) in self.0.iter().enumerate() {
            for col in 0..s.cols() {
                for row in 0..s.rows() {
                    let p = Place { screen, col, row };
                    if !taken.contains(&p) {
                        return p;
                    }
                }
            }
        }
        Place { screen: 0, col: 0, row: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grid() -> Grid {
        Grid(vec![Screen { area: (10, 10, 500, 400), cell: (100, 120) }, Screen { area: (-900, 0, 300, 250), cell: (100, 120) }])
    }
    #[test]
    fn finds_the_cell_under_the_hand() {
        let g = grid();
        assert_eq!(g.near(10, 10), Place { screen: 0, col: 0, row: 0 });
        assert_eq!(g.near(255, 120), Place { screen: 0, col: 2, row: 1 });
        assert_eq!(g.near(5000, 5000), Place { screen: 0, col: 4, row: 2 });
        assert_eq!(g.near(-790, 5), Place { screen: 1, col: 1, row: 0 });
        assert_eq!(g.corner(Place { screen: 1, col: 1, row: 1 }), (-800, 120));
    }
    #[test]
    fn nobody_shares_a_cell_while_there_is_room() {
        let g = grid();
        let mut taken = HashSet::new();
        let want = Place { screen: 0, col: 2, row: 1 };
        for _ in 0..15 {
            let p = g.free(want, &taken);
            assert!(g.valid(p) && taken.insert(p));
        }
        assert_eq!(g.free(want, &taken), want);
        assert_eq!(g.next(&taken).screen, 1, "на первом экране места больше нет");
        // Экран отключили: всё, что было на нём, переезжает.
        assert!(g.valid(g.free(Place { screen: 7, col: 40, row: 40 }, &HashSet::new())));
    }
}
