// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body that bends while it moves (docs/design/motion.md, "Bodies that
//! bend"): a frame that goes with its centre of mass, and in it a few shapes
//! that swing. All it needs of the masses are sums made once.
//! A shape too quick to follow may be given as a slower one, `f` times as
//! large with a square `f²` times as large: it then stands off as far under a
//! force at rest, and all sums and tables go with `f`.
//!
//! Point `k` of the body is at `c + A (X_k + S_k y)`. The shapes have a mass
//! of 1 (or `f²`, as said), are square to each other and move neither the centre of mass nor
//! the body as a whole, so `c` is the centre of mass always.

use glam::{DMat3, DVec3};

/// The pairs of turning speeds a [`Bending::pulls`] table goes with.
pub const PAIRS: [[usize; 2]; 6] = [[0, 0], [1, 1], [2, 2], [0, 1], [1, 2], [2, 0]];

/// How a body bends, in the axes it is told in.
#[derive(Clone, Debug, PartialEq)]
pub struct Bending {
    /// The square of the circular frequency of each shape.
    pub squares: Vec<f64>,
    /// `2 zeta omega` of each.
    pub damping: Vec<f64>,
    /// For each shape `a` the sum of `m X S_a'` over the masses.
    pub first: Vec<DMat3>,
    /// For the shapes `a` and `b` the sum of `m S_a S_b'`, row by row.
    pub second: Vec<DMat3>,
    /// How much stiffer the pull of the turning makes it: for each of
    /// [`PAIRS`] a table row by row, times the two speeds. None: it does not.
    pub pulls: Vec<Vec<f64>>,
    /// The places other bodies are joined to.
    pub nodes: Vec<BendNode>,
}

/// A place of a bending body that carries joints and loads.
#[derive(Clone, Debug, PartialEq)]
pub struct BendNode {
    pub at: DVec3,
    /// How far it moves, and how it turns, with each shape.
    pub ways: Vec<DVec3>,
    pub turns: Vec<DVec3>,
    /// How much nearer it comes along each axis when the body bends across:
    /// for a bending `y` half of `y' G y`, three tables `G` row by row. So a
    /// pull at the place stiffens the body. None: it does not.
    pub nearer: Vec<Vec<f64>>,
}

impl BendNode {
    /// `y' G z` for each axis.
    fn across(&self, y: &[f64], z: &[f64]) -> DVec3 {
        let n = y.len();
        let of = |g: &Vec<f64>| -> f64 {
            let rows = g.chunks_exact(n).zip(y);
            rows.map(|(row, y)| y * row.iter().zip(z).map(|(g, z)| g * z).sum::<f64>())
                .sum()
        };
        match &self.nearer[..] {
            [a, b, c] => DVec3::new(of(a), of(b), of(c)),
            _ => DVec3::ZERO,
        }
    }

    /// Where it is when the body is bent by `y`.
    pub(crate) fn place(&self, y: &[f64]) -> DVec3 {
        self.at + mixed(&self.ways, y) - 0.5 * self.across(y, y)
    }

    /// How it moves with each shape then.
    pub(crate) fn ways_at(&self, y: &[f64]) -> Vec<DVec3> {
        let n = y.len();
        let mut out = self.ways.clone();
        for (axis, g) in self.nearer.iter().enumerate() {
            for (way, row) in out.iter_mut().zip(g.chunks_exact(n)) {
                way[axis] -= row.iter().zip(y).map(|(g, y)| g * y).sum::<f64>();
            }
        }
        out
    }

    /// What its speed gains while the shapes go on at the speeds `z`.
    pub(crate) fn gained(&self, z: &[f64]) -> DVec3 {
        -self.across(z, z)
    }
}

/// The sum of `all`, each `by` times.
pub(crate) fn mixed(all: &[DVec3], by: &[f64]) -> DVec3 {
    all.iter().zip(by).map(|(v, y)| *v * *y).sum()
}

/// A mass of a body, from its centre of mass, with its way in each shape.
#[derive(Clone, Debug, PartialEq)]
pub struct MassPoint {
    pub mass: f64,
    pub at: DVec3,
    pub ways: Vec<DVec3>,
}

/// `a b'`.
fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// The sum of all products of the numbers of two tables.
fn dot(a: &DMat3, b: &DMat3) -> f64 {
    a.x_axis.dot(b.x_axis) + a.y_axis.dot(b.y_axis) + a.z_axis.dot(b.z_axis)
}

/// The sum of `u x v` when `n` is that of `u v'`.
fn axial(n: &DMat3) -> DVec3 {
    let at = |r: usize, c: usize| n.col(c)[r];
    DVec3::new(
        at(1, 2) - at(2, 1),
        at(2, 0) - at(0, 2),
        at(0, 1) - at(1, 0),
    )
}

fn trace(m: &DMat3) -> f64 {
    m.x_axis.x + m.y_axis.y + m.z_axis.z
}

/// `[w]x`.
fn cross(w: DVec3) -> DMat3 {
    DMat3::from_cols(w.cross(DVec3::X), w.cross(DVec3::Y), w.cross(DVec3::Z))
}

/// The sums `first` and `second` over `masses`.
pub fn sums(masses: &[MassPoint], shapes: usize) -> [Vec<DMat3>; 2] {
    let mut first = vec![DMat3::ZERO; shapes];
    let mut second = vec![DMat3::ZERO; shapes * shapes];
    for m in masses {
        for a in 0..shapes {
            first[a] += m.mass * outer(m.at, m.ways[a]);
            for b in 0..shapes {
                second[a * shapes + b] += m.mass * outer(m.ways[a], m.ways[b]);
            }
        }
    }
    [first, second]
}

/// The inertia of a bent body at a moment, in its own axes.
#[derive(Clone, Debug)]
pub(crate) struct Now {
    pub inertia: DMat3,
    /// What the change of each shape brings to the moment of momentum.
    pub carried: Vec<DVec3>,
    /// The inverse of `inertia - sum carried carried'`.
    left: DMat3,
}

impl Now {
    /// The accelerations `w'` and `y''` of `J w' + B y'' = torque`,
    /// `B' w' + y'' = pushes`.
    pub fn solve(&self, torque: DVec3, pushes: &[f64]) -> (DVec3, Vec<f64>) {
        let brought: DVec3 = self.carried.iter().zip(pushes).map(|(b, g)| *b * *g).sum();
        let turning = self.left * (torque - brought);
        let own = self.carried.iter().zip(pushes);
        (turning, own.map(|(b, g)| g - b.dot(turning)).collect())
    }
}

impl Bending {
    /// How many shapes it has.
    pub fn count(&self) -> usize {
        self.squares.len()
    }

    pub(crate) fn is_usable(&self) -> bool {
        let n = self.count();
        let sizes = self.damping.len() == n
            && self.first.len() == n
            && self.second.len() == n * n
            && (self.pulls.is_empty() || self.pulls.len() == PAIRS.len())
            && self.pulls.iter().all(|p| p.len() == n * n);
        let node = |k: &BendNode| {
            k.ways.len() == n
                && k.turns.len() == n
                && (k.nearer.is_empty() || k.nearer.len() == 3)
                && k.nearer.iter().all(|g| g.len() == n * n)
                && k.nearer.iter().flatten().all(|v| v.is_finite())
                && k.at.is_finite()
                && k.ways.iter().chain(&k.turns).all(|v| v.is_finite())
        };
        let numbers = self.damping.iter().chain(self.pulls.iter().flatten());
        n > 0
            && sizes
            && self.squares.iter().all(|w| *w > 0.0 && w.is_finite())
            && numbers.into_iter().all(|v| v.is_finite())
            && self.damping.iter().all(|d| *d >= 0.0)
            && self.first.iter().chain(&self.second).all(|m| m.is_finite())
            && self.nodes.iter().all(node)
    }

    /// `y' P z` for each of the pulls: what the turning speeds in the pair
    /// gain, as a table that is the same both ways.
    fn pulled(&self, y: &[f64], z: &[f64]) -> DMat3 {
        let n = self.count();
        let mut out = DMat3::ZERO;
        for ([i, j], p) in PAIRS.iter().zip(&self.pulls) {
            let row = |a: usize| -> f64 { (0..n).map(|b| p[a * n + b] * z[b]).sum() };
            let sum: f64 = (0..n).map(|a| y[a] * row(a)).sum();
            if i == j {
                out.col_mut(*i)[*i] = sum;
            } else {
                out.col_mut(*j)[*i] = 0.5 * sum;
                out.col_mut(*i)[*j] = 0.5 * sum;
            }
        }
        out
    }

    /// For each shape the sum of `m S_a (S y)'`.
    fn with(&self, y: &[f64]) -> Vec<DMat3> {
        let n = self.count();
        let row = |a: usize| (0..n).fold(DMat3::ZERO, |s, b| s + self.second[a * n + b] * y[b]);
        (0..n).map(row).collect()
    }

    /// Its inertia when it is bent by `y`; `own` is that of the body unbent.
    pub(crate) fn now(&self, own: &DMat3, y: &[f64]) -> Now {
        let n = self.count();
        let with = self.with(y);
        let mut places = 0.5 * trace(own) * DMat3::IDENTITY - *own;
        for a in 0..n {
            let once = self.first[a] * y[a];
            places += once + once.transpose() + with[a] * y[a];
        }
        let mut inertia = trace(&places) * DMat3::IDENTITY - places;
        // A body bent across the pull is shorter: what makes it stiffer
        // takes from its inertia, or energy would come from nowhere.
        if !self.pulls.is_empty() {
            inertia -= self.pulled(y, y);
        }
        let of = |a: usize| axial(&(self.first[a] + with[a].transpose()));
        let carried: Vec<DVec3> = (0..n).map(of).collect();
        let less = carried.iter().fold(inertia, |s, b| s - outer(*b, *b));
        Now {
            inertia,
            carried,
            left: less.inverse(),
        }
    }

    /// The torque and the pushes on the shapes that come from the motion
    /// itself: from the turning `w`, in the axes of the body, and the bending
    /// `y` with its speed `z`. On the right side of [`Now::solve`].
    pub(crate) fn own(&self, now: &Now, w: DVec3, y: &[f64], z: &[f64]) -> (DVec3, Vec<f64>) {
        let n = self.count();
        let mut torque = -w.cross(now.inertia * w);
        let held = |a: usize| -self.squares[a] * y[a] - self.damping[a] * z[a];
        let mut pushes: Vec<f64> = (0..n).map(held).collect();
        if !self.pulls.is_empty() {
            for ([i, j], p) in PAIRS.iter().zip(&self.pulls) {
                let speeds = w[*i] * w[*j];
                for (a, push) in pushes.iter_mut().enumerate() {
                    let row: f64 = (0..n).map(|b| p[a * n + b] * y[b]).sum();
                    *push -= speeds * row;
                }
            }
        }
        let (with, moving) = (self.with(y), self.with(z));
        // The sum of `m (X + S y) (S z)'`.
        let mut change = DMat3::ZERO;
        for a in 0..n {
            change += self.first[a] * z[a] + moving[a] * y[a];
        }
        torque -= 2.0 * (trace(&change) * w - change.transpose() * w);
        if !self.pulls.is_empty() {
            torque += 2.0 * (self.pulled(y, z) * w);
        }
        let outwards = outer(w, w) - w.length_squared() * DMat3::IDENTITY;
        let turned = cross(w);
        for (a, push) in pushes.iter_mut().enumerate() {
            *push -= dot(&outwards, &(self.first[a] + with[a])) + 2.0 * dot(&turned, &moving[a]);
        }
        (torque, pushes)
    }

    /// The energy of the motion about the centre of mass, and that of the
    /// bending.
    pub(crate) fn energy(&self, own: &DMat3, w: DVec3, y: &[f64], z: &[f64]) -> [f64; 2] {
        let now = self.now(own, y);
        let brought: DVec3 = now.carried.iter().zip(z).map(|(b, z)| *b * *z).sum();
        let swinging: f64 = z.iter().map(|z| z * z).sum();
        let bent: f64 = self.squares.iter().zip(y).map(|(k, y)| k * y * y).sum();
        let moving = 0.5 * (w.dot(now.inertia * w) + swinging) + w.dot(brought);
        [moving, 0.5 * bent]
    }

    /// The power its own damping takes.
    pub(crate) fn lost(&self, z: &[f64]) -> f64 {
        self.damping.iter().zip(z).map(|(d, z)| d * z * z).sum()
    }
}
