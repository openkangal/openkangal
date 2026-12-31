// SPDX-License-Identifier: AGPL-3.0-or-later
//! The board, what stands on it and the grid it is computed on.

use crate::error::{bad, BoardError};
use crate::stack::Sheet;

/// The flat shape of a board as triangles in its plane, mm.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub triangles: Vec<[[f64; 2]; 3]>,
}

impl Outline {
    /// A board without holes.
    pub fn rectangle(width: f64, height: f64) -> Outline {
        let [a, b] = [[0.0, 0.0], [width, height]];
        Outline {
            triangles: vec![[a, [width, 0.0], b], [a, b, [0.0, height]]],
        }
    }

    pub fn area(&self) -> f64 {
        self.triangles.iter().map(|t| cross(t).abs() / 2.0).sum()
    }

    /// The lowest and the highest corner.
    pub fn bounds(&self) -> [[f64; 2]; 2] {
        let mut out = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
        for p in self.triangles.iter().flatten() {
            for k in 0..2 {
                out[0][k] = out[0][k].min(p[k]);
                out[1][k] = out[1][k].max(p[k]);
            }
        }
        out
    }
}

/// Twice the area, above zero when anticlockwise.
fn cross([a, b, c]: &[[f64; 2]; 3]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Square cells, or nearly so, over the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub origin: [f64; 2],
    pub step: [f64; 2],
    pub count: [usize; 2],
    /// Cell by cell along the first axis, then the second: is its middle on
    /// the board?
    pub inside: Vec<bool>,
}

/// Cells of a grid at most.
const MOST_CELLS: usize = 4_000_000;

impl Grid {
    /// A grid with `cells` along the longer side of `outline`.
    pub fn over(outline: &Outline, cells: usize) -> Result<Grid, BoardError> {
        let [low, high] = outline.bounds();
        let size = [high[0] - low[0], high[1] - low[1]];
        let longest = size[0].max(size[1]);
        if !(longest.is_finite() && size[0] > 0.0 && size[1] > 0.0) {
            return Err(bad("the board has no area"));
        }
        let wanted = longest / cells.max(1) as f64;
        // Four at least: a narrow board still has a middle and two edges.
        let count = size.map(|s| ((s / wanted).ceil() as usize).max(4));
        if count[0].saturating_mul(count[1]) > MOST_CELLS {
            return Err(bad("the board has more cells than are computed"));
        }
        let step = [0, 1].map(|k| size[k] / count[k] as f64);
        let mut out = Grid {
            origin: low,
            step,
            count,
            inside: vec![false; count[0] * count[1]],
        };
        for t in &outline.triangles {
            out.mark(t);
        }
        if !out.inside.contains(&true) {
            return Err(bad("the board is too narrow for its cells"));
        }
        Ok(out)
    }

    fn mark(&mut self, t: &[[f64; 2]; 3]) {
        let whole = cross(t);
        if whole == 0.0 {
            return;
        }
        let [[i0, i1], [j0, j1]] = [0, 1].map(|k| {
            let at = t.map(|p| (p[k] - self.origin[k]) / self.step[k]);
            let low = at.iter().copied().fold(f64::INFINITY, f64::min);
            let high = at.iter().copied().fold(0.0, kangal_field::larger);
            let last = self.count[k] - 1;
            [(low.max(0.0) as usize).min(last), (high as usize).min(last)]
        });
        for j in j0..=j1 {
            for i in i0..=i1 {
                let p = self.middle([i, j]);
                let parts = [[t[0], t[1], p], [t[1], t[2], p], [t[2], t[0], p]];
                // A middle on the line between two triangles is in both.
                if parts.iter().all(|s| cross(s) / whole >= -1e-12) {
                    let n = self.number([i, j]);
                    self.inside[n] = true;
                }
            }
        }
    }

    pub fn number(&self, [i, j]: [usize; 2]) -> usize {
        j * self.count[0] + i
    }

    pub fn cell(&self, number: usize) -> [usize; 2] {
        [number % self.count[0], number / self.count[0]]
    }

    pub fn middle(&self, cell: [usize; 2]) -> [f64; 2] {
        [0, 1].map(|k| self.origin[k] + (cell[k] as f64 + 0.5) * self.step[k])
    }

    /// The place of a corner of the cells, counted along the first axis, then
    /// the second.
    pub(crate) fn corner(&self, number: usize) -> [f64; 2] {
        let row = self.count[0] + 1;
        let at = [number % row, number / row];
        [0, 1].map(|k| self.origin[k] + at[k] as f64 * self.step[k])
    }

    /// Of a cell, mm².
    pub fn area(&self) -> f64 {
        self.step[0] * self.step[1]
    }

    /// The numbers of the cells on the board.
    pub fn cells(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.inside.len()).filter(|n| self.inside[*n])
    }

    /// The cells of the board whose middle is in `r`; the nearest one when it
    /// is smaller than a cell. None when it lies beside the board.
    pub fn under(&self, r: &Rect) -> Vec<usize> {
        let found: Vec<usize> = (self.cells())
            .filter(|n| r.holds(self.middle(self.cell(*n))))
            .collect();
        if !found.is_empty() {
            return found;
        }
        let far = |n: &usize| {
            let p = self.middle(self.cell(*n));
            (p[0] - r.middle[0]).hypot(p[1] - r.middle[1])
        };
        let near = self.cells().min_by(|a, b| far(a).total_cmp(&far(b)));
        let reach = self.step[0].hypot(self.step[1]);
        near.filter(|n| far(n) <= reach).into_iter().collect()
    }
}

/// A rectangle on the board, turned about its middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub middle: [f64; 2],
    /// Along its own first and second axis, mm.
    pub size: [f64; 2],
    /// Radians, anticlockwise.
    pub turned: f64,
}

impl Rect {
    /// `p` in the axes of the rectangle, from its middle.
    pub fn own(&self, p: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.turned.sin_cos();
        let d = [p[0] - self.middle[0], p[1] - self.middle[1]];
        [cos * d[0] + sin * d[1], cos * d[1] - sin * d[0]]
    }

    pub fn holds(&self, p: [f64; 2]) -> bool {
        let own = self.own(p);
        (0..2).all(|k| own[k].abs() <= self.size[k] / 2.0)
    }

    pub fn corners(&self) -> [[f64; 2]; 4] {
        let (sin, cos) = self.turned.sin_cos();
        [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|[a, b]| {
            let (x, y) = (a * self.size[0], b * self.size[1]);
            [
                self.middle[0] + cos * x - sin * y,
                self.middle[1] + sin * x + cos * y,
            ]
        })
    }

    pub fn area(&self) -> f64 {
        self.size[0] * self.size[1]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
}

/// Where the heat goes that leaves a part through its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Top {
    /// Into the air.
    Air,
    /// Through a filler of so many K/W into a heat sink, which gives it to the
    /// air through so many K/W.
    Sink { filler: f64, sink: f64 },
    /// Through a filler into a wall that stays at a temperature, K.
    Wall { filler: f64, at: f64 },
}

/// A part with one junction, as two resistances from it say.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub place: Rect,
    pub side: Side,
    /// W.
    pub power: f64,
    /// From the junction to the board and to the top of the case, K/W.
    pub to_board: f64,
    pub to_case: f64,
    pub top: Top,
}

/// Plated holes through the whole board, evenly in a rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Vias {
    pub place: Rect,
    pub count: usize,
    /// As drilled, mm.
    pub diameter: f64,
    /// Of the copper on the wall, mm.
    pub plating: f64,
    /// Of what fills them, W/(mm·K); 0: air.
    pub filling: f64,
}

impl Vias {
    /// How much copper they are worth through the board, mm².
    pub(crate) fn section(&self, copper: f64) -> f64 {
        let hole = (self.diameter - 2.0 * self.plating).max(0.0);
        let circle = |d: f64| std::f64::consts::PI * d * d / 4.0;
        let one = circle(self.diameter) - circle(hole) * (1.0 - self.filling / copper);
        self.count as f64 * one
    }
}

/// A place where a layer has another share of copper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopperArea {
    pub place: Rect,
    /// The number of the layer, from the top.
    pub layer: usize,
    pub share: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub grid: Grid,
    pub sheet: Sheet,
    /// A later one counts where two overlap.
    pub copper: Vec<CopperArea>,
    pub vias: Vec<Vias>,
    pub parts: Vec<Part>,
}

impl Board {
    pub(crate) fn check(&self) -> Result<(), BoardError> {
        self.sheet.check()?;
        let above = |v: f64| v > 0.0 && v.is_finite();
        let real = |r: &Rect| {
            r.size.iter().all(|s| above(*s))
                && r.middle.iter().all(|m| m.is_finite())
                && r.turned.is_finite()
        };
        for p in &self.parts {
            let way = match p.top {
                Top::Air => true,
                Top::Sink { filler, sink } => filler >= 0.0 && above(sink),
                Top::Wall { filler, at } => filler >= 0.0 && above(at),
            };
            let sound = real(&p.place)
                && p.power.is_finite()
                && p.power >= 0.0
                && above(p.to_board)
                && above(p.to_case)
                && way;
            if !sound {
                return Err(bad(format!("{} has a value that cannot be", p.name)));
            }
            if self.grid.under(&p.place).is_empty() {
                return Err(bad(format!("{} does not stand on the board", p.name)));
            }
        }
        for v in &self.vias {
            let fits = above(v.diameter)
                && v.plating >= 0.0
                && 2.0 * v.plating <= v.diameter
                && v.filling >= 0.0
                && v.section(crate::COPPER) < v.place.area();
            if !(real(&v.place) && fits) {
                return Err(bad("the vias do not fit into their place"));
            }
        }
        let known = |c: &CopperArea| {
            c.layer < self.sheet.layers.len() && (0.0..=1.0).contains(&c.share) && real(&c.place)
        };
        if !self.copper.iter().all(known) {
            return Err(bad(
                "an area of copper is on a layer the board does not have",
            ));
        }
        Ok(())
    }

    /// The share of copper in each cell of layer `l`.
    pub(crate) fn shares(&self, l: usize) -> Vec<f64> {
        let mut out = vec![self.sheet.layers[l].share; self.grid.inside.len()];
        for c in self.copper.iter().filter(|c| c.layer == l) {
            for n in self.grid.under(&c.place) {
                out[n] = c.share;
            }
        }
        out
    }

    /// The part of the section of each cell that conducts through the board as
    /// copper does, by the vias.
    pub(crate) fn pierced(&self) -> Vec<f64> {
        let mut out = vec![0.0; self.grid.inside.len()];
        for v in &self.vias {
            let under = self.grid.under(&v.place);
            let share = v.section(crate::COPPER) / (under.len().max(1) as f64 * self.grid.area());
            for n in under {
                out[n] = (out[n] + share).min(1.0);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_where_the_board_is() {
        let grid = Grid::over(&Outline::rectangle(100.0, 40.0), 50).unwrap();
        assert_eq!(grid.count, [50, 20]);
        assert_eq!(grid.cells().count(), 1000);
        // An L of two rectangles: a quarter is missing.
        let mut l = Outline::rectangle(100.0, 50.0);
        let low = Outline::rectangle(50.0, 50.0).triangles;
        l.triangles
            .extend(low.iter().map(|t| t.map(|p| [p[0], p[1] + 50.0])));
        assert!((l.area() - 7500.0).abs() < 1e-9);
        let grid = Grid::over(&l, 40).unwrap();
        assert_eq!(grid.cells().count(), 1200);
        assert!(!grid.inside[grid.number([39, 39])]);
        assert!(Grid::over(&Outline::default(), 10).is_err());
    }

    #[test]
    fn a_turned_part_covers_its_cells() {
        let grid = Grid::over(&Outline::rectangle(100.0, 100.0), 100).unwrap();
        let mut r = Rect {
            middle: [50.0, 50.0],
            size: [40.0, 10.0],
            turned: 0.0,
        };
        assert_eq!(grid.under(&r).len(), 400);
        r.turned = std::f64::consts::FRAC_PI_4;
        // Turned by just 45 degrees the middles of the cells stand in rows
        // 1/sqrt 2 apart. Along the part -28 to 28 of them fit, across it -7
        // to 7, every other place taken: 29 * 8 + 28 * 7 cells, not 400.
        assert_eq!(grid.under(&r).len(), 428);
        // Cells of a quarter of the side come to its area.
        let fine = Grid::over(&Outline::rectangle(100.0, 100.0), 400).unwrap();
        let area = fine.under(&r).len() as f64 / 16.0;
        assert!((area / 400.0 - 1.0).abs() < 0.02, "{area}");
        // Smaller than a cell: the one it is on.
        r.size = [0.1, 0.1];
        assert_eq!(grid.under(&r).len(), 1);
        r.middle = [150.0, 50.0];
        assert!(grid.under(&r).is_empty());
    }

    #[test]
    fn vias_are_worth_their_copper() {
        let mut v = Vias {
            place: Rect {
                middle: [5.0, 5.0],
                size: [5.0, 5.0],
                turned: 0.0,
            },
            count: 25,
            diameter: 0.3,
            plating: 0.025,
            filling: 0.0,
        };
        let ring = std::f64::consts::PI * (0.15f64.powi(2) - 0.125f64.powi(2));
        assert!((v.section(crate::COPPER) - 25.0 * ring).abs() < 1e-12);
        v.filling = crate::COPPER;
        let full = std::f64::consts::PI * 0.15f64.powi(2);
        assert!((v.section(crate::COPPER) - 25.0 * full).abs() < 1e-12);
    }
}
