// SPDX-License-Identifier: AGPL-3.0-or-later
//! A linkage under the hand (docs/design/quick-joining.md, "A linkage under
//! the hand"): one point of one body is pulled to a place, and every body tied
//! to it follows, so that the relations go on holding. The pull acts only
//! inside the motions the relations leave (Buss 2009: pseudo-inverse with a
//! damped second task).

use crate::linalg::Qrcp;
use crate::rigid::{add, cross, dot, norm, scale, sub, Rigid, RigidOptions, V3};

/// Rounds in one pull.
const ROUNDS: usize = 40;
/// A step smaller than this (mm) ends it.
const STILL: f64 = 1e-10;
/// The damping of the pull as a share of the size of its derivative: where
/// the linkage is stretched dead the pull has no slope left.
const DAMPING: f64 = 1e-3;

impl Rigid {
    /// Moves the bodies so that `point` of `body` (in the body's own
    /// coordinates) comes as near to `target` as the relations let it. The
    /// pull of one round is cut to `reach` (mm), so that the linkage does not
    /// jump to its other way of closing. The gap left, or `None` with the
    /// bodies as they were when the relations could not be kept.
    pub fn pull(
        &mut self,
        body: usize,
        point: V3,
        target: V3,
        reach: f64,
        options: &RigidOptions,
    ) -> Option<f64> {
        let original = self.poses();
        // Moved without turning where that is enough: a part that hangs free
        // in space is not to tumble after the cursor.
        let mut straight = self.clone();
        let near = straight.drawn(body, point, target, reach, options, false);
        if near.is_some_and(|gap| gap < 1e-6) {
            self.bodies = straight.bodies;
            return near;
        }
        let gap = self.drawn(body, point, target, reach, options, true);
        if gap.is_none() {
            for (b, p) in self.bodies.iter_mut().zip(original) {
                b.pose = p;
            }
        }
        gap
    }

    /// [`Rigid::pull`] with turns or without; the bodies stand anywhere when
    /// it fails.
    fn drawn(
        &mut self,
        body: usize,
        point: V3,
        target: V3,
        reach: f64,
        options: &RigidOptions,
        turn: bool,
    ) -> Option<f64> {
        let length = options.length.max(1e-9);
        let (cols, n) = self.columns();
        let c = (*cols.get(body)?)?;
        for _ in 0..ROUNDS {
            let bases = self.bases(&self.poses());
            let (r, _, mut jt) = self.linearise(&bases, length);
            if !turn {
                for v in jt.iter_mut().flat_map(|row| row.chunks_mut(6)) {
                    v[3..].fill(0.0);
                }
            }
            let qr = Qrcp::with_tolerance(n, &jt, 1e-9);
            let back: Vec<f64> = r.iter().map(|v| -v).collect();
            let mut step = qr.min_norm_solve(&back);
            step.resize(n, 0.0);
            // How the point moves with the body's six unknowns.
            let pose = self.bodies[body].pose;
            let at = pose.point(point);
            let arm = sub(at, pose.t);
            let k: [[f64; 6]; 3] = std::array::from_fn(|i| {
                let mut e = [0.0; 3];
                e[i] = 1.0;
                let w = scale(cross(arm, e), if turn { 1.0 / length } else { 0.0 });
                [e[0], e[1], e[2], w[0], w[1], w[2]]
            });
            let moves = |x: &[f64]| -> V3 {
                std::array::from_fn(|i| (0..6).map(|j| k[i][j] * x[c + j]).sum())
            };
            let mut wish = sub(target, at);
            let far = norm(wish);
            if reach > 0.0 && far > reach {
                wish = scale(wish, reach / far);
            }
            let wish = sub(wish, moves(&step));
            // The motions the relations leave, one per column past the rank.
            let free: Vec<Vec<f64>> = (qr.rank..n)
                .map(|j| {
                    let mut y = vec![0.0; n];
                    y[j] = 1.0;
                    qr.apply_q(&mut y);
                    y
                })
                .collect();
            let along: Vec<V3> = free.iter().map(|z| moves(z)).collect();
            let size: f64 = k.iter().flatten().map(|v| v * v).sum();
            let damp = DAMPING * DAMPING * size;
            let mut m = [[0.0; 3]; 3];
            for (i, row) in m.iter_mut().enumerate() {
                row[i] = damp;
                for (j, v) in row.iter_mut().enumerate() {
                    *v += along.iter().map(|a| a[i] * a[j]).sum::<f64>();
                }
            }
            let Some(weight) = solve3(&m, wish) else {
                break;
            };
            for (z, a) in free.iter().zip(&along) {
                let s = dot(*a, weight);
                step.iter_mut().zip(z).for_each(|(x, v)| *x += s * v);
            }
            if step.iter().any(|v| !v.is_finite()) {
                break;
            }
            let poses = self.poses_at(&step, &cols, length);
            for (b, p) in self.bodies.iter_mut().zip(poses) {
                b.pose = p;
            }
            if step.iter().all(|v| v.abs() < STILL) {
                break;
            }
        }
        // Back onto the relations, without the pull.
        let settle = RigidOptions {
            max_iterations: 8,
            ..*options
        };
        let (_, residual) = self.iterate(&settle, turn);
        if !(residual <= options.tolerance * 10.0) {
            return None;
        }
        Some(norm(sub(self.bodies[body].pose.point(point), target)))
    }
}

/// The solution of a symmetric system of three.
fn solve3(m: &[[f64; 3]; 3], b: V3) -> Option<V3> {
    let c = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let det = dot(m[0], c[0]);
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let sum = (0..3).fold([0.0; 3], |s, i| add(s, scale(c[i], b[i])));
    Some(scale(sum, 1.0 / det))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rigid::{rotation, Pose, Relation};

    const POINT: V3 = [45.0, 25.0, 0.0];

    /// Four bars: base 100, crank 30, coupler 90, rocker 60, each turning
    /// about z.
    fn four_bars() -> Rigid {
        let mut s = Rigid::new();
        let at = |t: V3, degrees: f64| Pose {
            rot: rotation([0.0, 0.0, degrees.to_radians()]),
            t,
        };
        let ground = s.body(Pose::IDENTITY, true);
        let crank = s.body(at([0.0; 3], 57.509902), false);
        let tip = s.bodies[crank].pose.point([30.0, 0.0, 0.0]);
        let coupler = s.body(at(tip, 22.671058), false);
        let rocker = s.body(at([100.0, 0.0, 0.0], 90.801616), false);
        let joints = [
            ((crank, [0.0; 3]), (ground, [0.0; 3])),
            ((coupler, [0.0; 3]), (crank, [30.0, 0.0, 0.0])),
            ((coupler, [90.0, 0.0, 0.0]), (rocker, [60.0, 0.0, 0.0])),
            ((rocker, [0.0; 3]), (ground, [100.0, 0.0, 0.0])),
        ];
        let z = [0.0, 0.0, 1.0];
        for (tag, (a, b)) in joints.into_iter().enumerate() {
            s.relate(Relation::PointPoint { a, b }, tag as u32);
            let sign = Some(1.0);
            let (a, b) = ((a.0, z), (b.0, z));
            s.relate(Relation::Parallel { a, b, sign }, tag as u32);
        }
        assert!(s.solve(&RigidOptions::default()).converged);
        s
    }

    fn degrees(s: &Rigid, body: usize) -> f64 {
        let r = s.bodies[body].pose.rot;
        r[1][0].atan2(r[0][0]).to_degrees()
    }

    #[test]
    fn a_point_of_the_coupler_takes_all_bars_along() {
        let mut s = four_bars();
        let start = s.bodies[2].pose.point(POINT);
        assert!((start[0] - 48.001596).abs() < 1e-4, "{start:?}");
        assert!((start[1] - 65.717651).abs() < 1e-4, "{start:?}");
        let to = [36.684348, 67.981332, 0.0];
        let gap = s.pull(2, POINT, to, 20.0, &RigidOptions::default());
        assert!(gap.unwrap() < 1e-5, "{gap:?}");
        for (body, want) in [(1, 86.157791), (2, 18.602283), (3, 102.211950)] {
            let got = degrees(&s, body);
            assert!((got - want).abs() < 1e-4, "{body}: {got}");
        }
        assert!(s.analyse(&RigidOptions::default()).converged);
    }

    #[test]
    fn what_it_cannot_reach_it_comes_near_to() {
        let mut s = four_bars();
        let to = [36.684348, 67.981332, 0.0];
        s.pull(2, POINT, to, 20.0, &RigidOptions::default());
        let above = [to[0], to[1] + 20.0, 0.0];
        let mut gap = f64::INFINITY;
        for _ in 0..5 {
            gap = s
                .pull(2, POINT, above, 20.0, &RigidOptions::default())
                .unwrap();
        }
        assert!((gap - 19.9876).abs() < 1e-3, "{gap}");
        assert!(s.analyse(&RigidOptions::default()).converged);
    }

    #[test]
    fn a_fixed_body_is_not_pulled() {
        let mut s = four_bars();
        let before = s.bodies.clone();
        let got = s.pull(0, [0.0; 3], [5.0, 0.0, 0.0], 1.0, &RigidOptions::default());
        assert_eq!(got, None);
        assert_eq!(s.bodies, before);
    }
}
