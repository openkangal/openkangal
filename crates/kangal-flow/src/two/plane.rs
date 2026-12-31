// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of a box lies on one side of a plane, and where the plane stands when that
//! part is known (Scardovelli and Zaleski 2000).

use glam::DVec3;

/// Thinner than this part of the others a side counts for nothing: the formulas divide by it.
const FLAT: f64 = 1e-6;

/// The box: how far it reaches along the normal of the plane by each of its sides.
struct Reach {
    /// Rising, their sum is one.
    m: [f64; 3],
    /// The sum before.
    all: f64,
}

impl Reach {
    fn new(normal: DVec3, size: DVec3) -> Reach {
        let r = (normal * size).abs();
        let all = r.x + r.y + r.z;
        let mut m = [r.x / all, r.y / all, r.z / all];
        m.sort_by(f64::total_cmp);
        Reach { m, all }
    }

    /// The part below a plane at `a`, from 0 at the lowest corner to 1 at the highest.
    fn below(&self, a: f64) -> f64 {
        if a <= 0.0 {
            0.0
        } else if a >= 1.0 {
            1.0
        } else if a > 0.5 {
            1.0 - self.lower_half(1.0 - a)
        } else {
            self.lower_half(a)
        }
    }

    fn lower_half(&self, a: f64) -> f64 {
        let [m1, m2, m3] = self.m;
        if m1 < FLAT {
            return if m2 < FLAT {
                a / m3
            } else if a < m2 {
                a * a / (2.0 * m2 * m3)
            } else {
                (a - 0.5 * m2) / m3
            };
        }
        let six = 6.0 * m1 * m2 * m3;
        let both = m1 + m2;
        // A form for each range: one for all would take large numbers from each other.
        if a < m1 {
            return a * a * a / six;
        }
        if a < m2 {
            return (a * (a - m1) + m1 * m1 / 3.0) / (2.0 * m2 * m3);
        }
        if both <= m3 && a >= both {
            return (a - 0.5 * both) / m3;
        }
        let corner = |m: f64| m * m * (m - 3.0 * a);
        let v = match a < m3 {
            true => a * a * (3.0 * both - a) + corner(m1) + corner(m2),
            false => a * a * (3.0 - 2.0 * a) + corner(m1) + corner(m2) + corner(m3),
        };
        (v / six).clamp(0.0, 1.0)
    }

    /// How the part grows with the plane: the cut through the box.
    fn cut(&self, a: f64) -> f64 {
        let [m1, m2, m3] = self.m;
        let a = a.min(1.0 - a);
        if m1 < FLAT {
            return match a < m2 && m2 >= FLAT {
                true => a / (m2 * m3),
                false => 1.0 / m3,
            };
        }
        if a < m1 {
            return a * a / (2.0 * m1 * m2 * m3);
        }
        if a < m2 {
            return (2.0 * a - m1) / (2.0 * m2 * m3);
        }
        let square = |v: f64| if v > 0.0 { v * v } else { 0.0 };
        let v = square(a) - square(a - m1) - square(a - m2) - square(a - m3) + square(a - m1 - m2);
        v / (2.0 * m1 * m2 * m3)
    }

    /// The other way round.
    fn at(&self, part: f64) -> f64 {
        if part > 0.5 {
            return 1.0 - self.at(1.0 - part);
        }
        let (mut low, mut high) = (0.0, 0.5);
        // As if it were flat.
        let mut a = (part * self.m[2]).min(0.5);
        for _ in 0..60 {
            let off = self.below(a) - part;
            if off.abs() <= 1e-15 {
                break;
            }
            if off > 0.0 {
                high = a;
            } else {
                low = a;
            }
            // By the slope, but never out of what is known.
            let next = a - off / self.cut(a);
            let next = if next > low && next < high {
                next
            } else {
                0.5 * (low + high)
            };
            let done = (next - a).abs() < 1e-13;
            a = next;
            if done {
                break;
            }
        }
        a
    }
}

/// The part of a box of this `size` on the side of the plane against its `normal`; `ahead`:
/// from the middle of the box to the plane along the normal.
pub(super) fn part_behind(normal: DVec3, size: DVec3, ahead: f64) -> f64 {
    let r = Reach::new(normal, size);
    r.below(0.5 + ahead / r.all)
}

/// Where the plane stands, from the middle of the box, that leaves this part behind it.
pub(super) fn plane_at(normal: DVec3, size: DVec3, part: f64) -> f64 {
    let r = Reach::new(normal, size);
    (r.at(part.clamp(0.0, 1.0)) - 0.5) * r.all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counted on a fine grid of points.
    fn counted(normal: DVec3, size: DVec3, ahead: f64) -> f64 {
        const N: usize = 60;
        let at = |i: usize| (i as f64 + 0.5) / N as f64 - 0.5;
        let mut inside = 0;
        for i in 0..N * N * N {
            let p = DVec3::new(at(i % N), at(i / N % N), at(i / N / N)) * size;
            inside += usize::from(p.dot(normal) < ahead);
        }
        inside as f64 / (N * N * N) as f64
    }

    #[test]
    fn the_part_behind_a_plane_is_that_of_the_points() {
        let size = DVec3::new(1.0, 2.0, 0.5);
        for n in [
            DVec3::X,
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.2, -0.5, 0.9),
            DVec3::new(-1.0, 0.45, 2.1),
            DVec3::new(0.02, 1.0, 0.3),
        ] {
            let n = n.normalize();
            for k in -6..=6 {
                let ahead = 0.15 * f64::from(k);
                let (told, seen) = (part_behind(n, size, ahead), counted(n, size, ahead));
                // Planes along the sides meet a whole layer of points at once.
                assert!((told - seen).abs() < 0.01, "{n} {ahead}: {told} {seen}");
            }
        }
    }

    #[test]
    fn a_plane_is_found_again_from_the_part_behind_it() {
        let size = DVec3::new(0.7, 1.0, 1.3);
        for n in [
            DVec3::Z,
            DVec3::new(1e-9, 0.0, -1.0),
            DVec3::new(1e-5, 0.4, -1.0),
            DVec3::new(3.0, -2.0, 1.0),
            DVec3::ONE,
        ] {
            let n = n.normalize();
            for part in [1e-9, 1e-4, 0.03, 0.3, 0.5, 0.77, 1.0 - 1e-6] {
                let back = part_behind(n, size, plane_at(n, size, part));
                assert!((back - part).abs() < 1e-10, "{n} {part}: {back}");
            }
        }
    }
}
