// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fills of a 3D printer as field leaves (docs/design/infill.md).
//!
//! A leaf gives the distance to the middle of the nearest wall (or strut);
//! the expression takes half a wall off it, a constant or a field. So the
//! wall can change over the part and the pattern stays.

mod outline;
#[cfg(test)]
mod tests;
mod tree;
mod walls;

pub use outline::{Outline, OutlineError};
pub use tree::{Tree, TreeError};

use crate::interval::Interval;
use crate::kind::DistanceKind;
use crate::leaf::DistanceLeaf;
use crate::texture::{atan2, frame};
use glam::DVec3;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// What the walls of a fill look like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InfillPattern {
    /// Parallel walls.
    Lines,
    /// Two sets of walls, square cells.
    Grid,
    /// Three sets of walls through common points.
    Triangles,
    /// Three sets of walls, one moved by half a cell.
    TriangleHexagons,
    Honeycomb,
    /// Parallel walls that wave.
    Wavy,
    /// Closed cells in the shape of a cross.
    Cross,
    /// Cubes that stand on a corner.
    CornerCubes,
    /// Four sets of planes: tetrahedra with their corners cut, and small
    /// whole ones.
    QuarterCubes,
    /// Cells of six and four sides that fill space.
    SpaceHoneycomb,
    /// Walls at even distances from the outline.
    Rings,
    /// One wall from the outline to the middle.
    Spiral,
    /// Branches under what needs holding; they join on the way down.
    Tree,
}

impl InfillPattern {
    pub const ALL: [InfillPattern; 13] = [
        InfillPattern::Lines,
        InfillPattern::Grid,
        InfillPattern::Triangles,
        InfillPattern::TriangleHexagons,
        InfillPattern::Honeycomb,
        InfillPattern::Wavy,
        InfillPattern::Cross,
        InfillPattern::CornerCubes,
        InfillPattern::QuarterCubes,
        InfillPattern::SpaceHoneycomb,
        InfillPattern::Rings,
        InfillPattern::Spiral,
        InfillPattern::Tree,
    ];

    /// The name in files and scripts.
    pub fn name(self) -> &'static str {
        match self {
            InfillPattern::Lines => "lines",
            InfillPattern::Grid => "grid",
            InfillPattern::Triangles => "triangles",
            InfillPattern::TriangleHexagons => "triangles_hexagons",
            InfillPattern::Honeycomb => "honeycomb",
            InfillPattern::Wavy => "wavy",
            InfillPattern::Cross => "cross",
            InfillPattern::CornerCubes => "corner_cubes",
            InfillPattern::QuarterCubes => "quarter_cubes",
            InfillPattern::SpaceHoneycomb => "space_honeycomb",
            InfillPattern::Rings => "rings",
            InfillPattern::Spiral => "spiral",
            InfillPattern::Tree => "tree",
        }
    }

    pub fn from_name(name: &str) -> Option<InfillPattern> {
        InfillPattern::ALL.into_iter().find(|p| p.name() == name)
    }

    /// Is it made from the outline of the body at every height?
    pub fn reads_outline(self) -> bool {
        matches!(
            self,
            InfillPattern::Rings | InfillPattern::Spiral | InfillPattern::Tree
        )
    }

    /// The cell that fills `density` (0 to 1) of space with walls of `wall`;
    /// none for a share or a wall that makes no fill. For the tree it is the
    /// share right under a flat top.
    pub fn cell_for(self, wall: f64, density: f64) -> Option<f64> {
        if !(wall.is_finite() && wall > 0.0 && density > 0.0 && density < 0.95) {
            return None;
        }
        let cell = match self {
            InfillPattern::Rings | InfillPattern::Spiral => wall / density,
            InfillPattern::Tree => 0.5 * wall * (PI / density).sqrt(),
            _ => {
                let mut far = self.far();
                far.sort_by(f64::total_cmp);
                let at = (density * far.len() as f64) as usize;
                0.5 * wall / far[at.min(far.len() - 1)].max(1e-9)
            }
        };
        cell.is_finite().then_some(cell)
    }

    /// How far places spread evenly over many cells are from a wall, in
    /// cells.
    fn far(self) -> Vec<f64> {
        (0..40_000)
            .map(|n| walls::distance(self, spread(n) * 64.0))
            .collect()
    }

    /// The part of space (0 to 1) that walls of `wall` cells fill, of a
    /// pattern that does not read the outline.
    pub fn share(self, wall: f64) -> f64 {
        let far = self.far();
        far.iter().filter(|d| **d < 0.5 * wall).count() as f64 / far.len() as f64
    }
}

/// The place `n` of a row that covers the unit cube evenly.
pub fn spread(n: usize) -> DVec3 {
    // One over the root of x⁴ = x + 1, and its powers.
    const STEP: DVec3 = DVec3::new(
        0.819_172_513_396_164_4,
        0.671_043_606_703_789_3,
        0.549_700_477_901_970_1,
    );
    (STEP * (n as f64 + 0.5)).fract()
}

/// Axes of a fill: the last is the build direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    pub origin: DVec3,
    pub along: [DVec3; 3],
}

impl Axes {
    /// `up` is a unit vector; the walls are turned about it by `turn`.
    pub fn new(origin: DVec3, up: DVec3, turn: f64) -> Axes {
        let (a, b) = frame(up);
        let (sin, cos) = (crate::det::sin(turn), crate::det::cos(turn));
        Axes {
            origin,
            along: [a * cos + b * sin, b * cos - a * sin, up],
        }
    }

    /// Axes in the middle of a box, on its lowest point along `up`.
    pub fn of_box(lo: DVec3, hi: DVec3, up: DVec3, turn: f64) -> Axes {
        let half = 0.5 * (hi - lo);
        let down = half.dot(up.abs());
        Axes::new(0.5 * (lo + hi) - up * down, up, turn)
    }

    pub fn local(&self, p: DVec3) -> DVec3 {
        let q = p - self.origin;
        DVec3::from(self.along.map(|a| q.dot(a)))
    }

    pub fn world(&self, q: DVec3) -> DVec3 {
        let [a, b, c] = self.along;
        self.origin + a * q.x + b * q.y + c * q.z
    }

    /// A box in these axes that holds the box `lo`, `hi`.
    pub fn local_box(&self, lo: DVec3, hi: DVec3) -> (DVec3, DVec3) {
        let middle = self.local(0.5 * (lo + hi));
        let half = 0.5 * (hi - lo);
        let half = DVec3::from(self.along.map(|a| half.dot(a.abs())));
        // Room for rounding, so the box really holds the other.
        let half = half + DVec3::splat(1e-12) * (1.0 + middle.abs() + half);
        (middle - half, middle + half)
    }
}

/// The walls of a fill: how far a place is from the middle of the nearest.
#[derive(Debug)]
pub struct Infill {
    name: String,
    pattern: InfillPattern,
    cell: f64,
    axes: Axes,
    outline: Option<Arc<Outline>>,
    tree: Option<Arc<Tree>>,
}

impl Infill {
    /// A pattern that does not depend on the body.
    pub fn new(name: impl Into<String>, pattern: InfillPattern, cell: f64, axes: Axes) -> Infill {
        Infill {
            name: name.into(),
            pattern,
            cell: cell.max(1e-6),
            axes,
            outline: None,
            tree: None,
        }
    }

    /// Rings or a spiral within `outline`.
    pub fn within(
        name: impl Into<String>,
        pattern: InfillPattern,
        cell: f64,
        outline: Arc<Outline>,
    ) -> Infill {
        let axes = *outline.axes();
        Infill {
            outline: Some(outline),
            ..Infill::new(name, pattern, cell, axes)
        }
    }

    pub fn of_tree(name: impl Into<String>, cell: f64, axes: Axes, tree: Arc<Tree>) -> Infill {
        Infill {
            tree: Some(tree),
            ..Infill::new(name, InfillPattern::Tree, cell, axes)
        }
    }

    /// From the ring at `depth` under the outline. The first is a cell in: the
    /// outline itself is the skin's place.
    fn ring(&self, depth: f64) -> f64 {
        let n = (depth / self.cell).round().max(1.0);
        (depth - n * self.cell).abs()
    }

    /// The least and most of [`Self::ring`] for depths from `a` to `b`.
    fn ring_range(&self, a: f64, b: f64) -> [f64; 2] {
        let c = self.cell;
        let (x, y) = (self.ring(a), self.ring(b));
        let holds = |first: f64| {
            // One of first, first + c, ... within the depths?
            let n = ((a - first) / c).ceil().max(0.0);
            first + n * c <= b
        };
        let least = if holds(c) { 0.0 } else { x.min(y) };
        let most = x.max(y);
        let most = if holds(1.5 * c) {
            most.max(0.5 * c)
        } else {
            most
        };
        [least, most]
    }

    /// How much a spiral is steeper than rings at `r` from its axis.
    fn steeper(&self, r: f64) -> f64 {
        let turn = self.cell / (TAU * r.max(1e-9));
        (1.0 + turn * turn).sqrt()
    }

    fn spiral(&self, q: DVec3, depth: f64) -> f64 {
        let at = depth / self.cell - atan2(q.y, q.x) / TAU;
        let off = (at - at.round()).abs() * self.cell;
        off / self.steeper(q.truncate().length())
    }
}

impl DistanceLeaf for Infill {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        // An outline may jump from one height to the next.
        if self.outline.is_some() {
            DistanceKind::Field
        } else {
            DistanceKind::Bound
        }
    }

    fn eval(&self, p: DVec3) -> f64 {
        let q = self.axes.local(p);
        if let Some(tree) = &self.tree {
            return tree.distance(q);
        }
        let Some(outline) = &self.outline else {
            return walls::distance(self.pattern, q / self.cell) * self.cell;
        };
        let depth = outline.depth_local(q);
        match self.pattern {
            InfillPattern::Spiral => self.spiral(q, depth),
            _ => self.ring(depth),
        }
    }

    fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        let slack = |a: f64, b: f64| {
            let s = 1e-9 * (1.0 + a.abs().max(b.abs()));
            Interval::new(a - s, b + s)
        };
        let Some(outline) = &self.outline else {
            let c = 0.5 * (lo + hi);
            let r = 0.5 * (hi - lo).length();
            let d = self.eval(c);
            return slack((d - r).max(0.0), d + r);
        };
        let (a, b) = self.axes.local_box(lo, hi);
        let [least, most] = outline.depths(a, b);
        if self.pattern != InfillPattern::Spiral {
            let [x, y] = self.ring_range(least, most);
            return slack(x, y);
        }
        let all = Interval::new(0.0, 0.5 * self.cell);
        // Round the axis, and where the angle starts again, anything.
        if a.y <= 0.0 && b.y >= 0.0 && a.x <= 0.0 {
            return all;
        }
        let angles = [(a.x, a.y), (a.x, b.y), (b.x, a.y), (b.x, b.y)].map(|(x, y)| atan2(y, x));
        let from = angles.iter().copied().fold(f64::INFINITY, f64::min) / TAU;
        let to = angles.iter().copied().fold(f64::NEG_INFINITY, f64::max) / TAU;
        let (u, v) = (least / self.cell - to, most / self.cell - from);
        if v - u >= 1.0 {
            return all;
        }
        let off = |x: f64| (x - x.round()).abs();
        let holds = |x: f64| (u - x).ceil() + x <= v;
        let low = if holds(0.0) { 0.0 } else { off(u).min(off(v)) };
        let high = if holds(0.5) { 0.5 } else { off(u).max(off(v)) };
        // The nearest place of the box to the axis, and the farthest.
        let near = DVec3::ZERO.clamp(a, b).truncate().length();
        let far = a.abs().max(b.abs()).truncate().length();
        slack(
            low * self.cell / self.steeper(near),
            high * self.cell / self.steeper(far),
        )
    }
}

/// How deep a place lies under the outline of a body at its height, as a
/// leaf: above zero inside.
#[derive(Debug)]
pub struct Depth {
    name: String,
    outline: Arc<Outline>,
}

impl Depth {
    pub fn new(name: impl Into<String>, outline: Arc<Outline>) -> Depth {
        Depth {
            name: name.into(),
            outline,
        }
    }
}

impl DistanceLeaf for Depth {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Field
    }

    fn eval(&self, p: DVec3) -> f64 {
        self.outline.depth(p)
    }

    fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        let (a, b) = self.outline.axes().local_box(lo, hi);
        let [least, most] = self.outline.depths(a, b);
        let s = 1e-9 * (1.0 + least.abs().max(most.abs()));
        Interval::new(least - s, most + s)
    }
}
