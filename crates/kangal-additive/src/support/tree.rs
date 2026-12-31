// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trees: from every place that is held a branch goes down, no flatter than
//! 45°, and joins its nearest neighbour as soon as the two can meet. What
//! cannot join goes straight down.

use super::zone::Zone;
use super::{Rules, Shape};
use crate::PrintError;
use glam::DVec3;

/// More places are not held one by one: that is refused.
const MOST: usize = 4000;
/// A branch never gets thicker than so many pitches.
const THICKEST: f64 = 0.5;
/// Longer than so many times its thickness a branch is told to be thin: a
/// preset of ours.
const SLENDER: f64 = 30.0;

/// A piece of a branch with its half thicknesses, in the printer.
#[derive(Clone, Copy, Debug)]
pub(super) struct Branch {
    pub ends: [DVec3; 2],
    pub radius: [f64; 2],
}

impl Branch {
    /// How far `q` is outside it.
    pub fn outside(&self, q: DVec3) -> f64 {
        let [a, b] = self.ends;
        let d = b - a;
        let long = d.length_squared();
        let t = if long > 0.0 {
            (q - a).dot(d) / long
        } else {
            0.0
        };
        let t = t.clamp(0.0, 1.0);
        let radius = self.radius[0] + t * (self.radius[1] - self.radius[0]);
        (q - (a + d * t)).length() - radius
    }

    /// Its box, larger by `more`.
    pub fn bounds(&self, more: f64) -> [DVec3; 2] {
        let r = DVec3::splat(self.radius[0].max(self.radius[1]) + more);
        let [a, b] = self.ends;
        [a.min(b) - r, a.max(b) + r]
    }
}

/// A branch on its way down.
#[derive(Clone, Copy)]
struct Tip {
    at: DVec3,
    /// So many places hang on it.
    carries: usize,
}

struct Grower<'a> {
    zone: &'a Zone<'a>,
    shape: &'a Shape,
    rules: &'a Rules,
    out: Vec<Branch>,
    slender: usize,
}

impl Grower<'_> {
    fn radius(&self, carries: usize) -> f64 {
        let own = 0.5 * self.shape.thick * (carries as f64).sqrt();
        own.min(THICKEST * self.shape.pitch)
            .max(0.5 * self.shape.thick)
    }

    /// Is the way from `a` to `b` clear of the part?
    fn clear(&self, a: DVec3, b: DVec3, radius: f64) -> bool {
        let step = 0.5 * self.zone.grid.frame.cell;
        let n = ((b - a).length() / step).ceil().max(1.0) as usize;
        (0..=n).all(|i| {
            let q = a.lerp(b, i as f64 / n as f64);
            self.zone.from_part(q) >= radius + self.shape.gap
        })
    }

    fn put(&mut self, a: DVec3, b: DVec3, radius: [f64; 2]) {
        self.out.push(Branch {
            ends: [a, b],
            radius,
        });
    }

    /// May a branch stand below `q`? On the plate always; on the part only
    /// where that is allowed.
    fn may_stand(&self, q: DVec3, radius: f64) -> bool {
        !self.rules.plate_only || self.clear(q, q.with_z(0.0), radius)
    }

    /// Straight down to the plate or the part.
    fn stand(&mut self, tip: Tip) {
        let radius = self.radius(tip.carries);
        let step = 0.5 * self.zone.grid.frame.cell;
        let mut q = tip.at;
        while q.z > 0.0 && self.zone.from_part(q - DVec3::Z * step) > 0.0 {
            q.z -= step;
        }
        let long = tip.at.z - q.z.max(0.0);
        self.slender += usize::from(long > SLENDER * 2.0 * radius);
        if q.z <= 0.0 {
            q.z = 0.0;
            // A foot, so that it does not topple.
            let foot = DVec3::Z * radius.min(tip.at.z);
            self.put(tip.at, q + foot, [radius; 2]);
            self.put(q + foot, q, [radius, 1.8 * radius]);
            return;
        }
        // On the part it stands on a neck too.
        let end = match self.rules.below > 0.0 {
            true => {
                let up = self.rules.below + 0.5 * self.shape.neck;
                q + DVec3::Z * up.min(tip.at.z - q.z)
            }
            false => q - DVec3::Z * step,
        };
        let neck = q + DVec3::Z * (self.shape.neck_height + self.rules.below).min(tip.at.z - q.z);
        self.put(tip.at, neck, [radius; 2]);
        self.put(neck, end, [radius, 0.5 * self.shape.neck]);
    }
}

/// Where `a` and `b` meet when both go down by 45°.
fn meeting(a: DVec3, b: DVec3) -> DVec3 {
    let (high, low) = if a.z >= b.z { (a, b) } else { (b, a) };
    let flat = (low - high).with_z(0.0);
    let far = flat.length();
    let z = 0.5 * (high.z + low.z - far);
    if z >= low.z {
        return low;
    }
    let along = flat.normalize_or(DVec3::ZERO);
    (high + along * (high.z - z)).with_z(z)
}

/// The branches of all trees below what hangs.
pub(super) fn grow(
    zone: &Zone,
    shape: &Shape,
    rules: &Rules,
) -> Result<(Vec<Branch>, usize), PrintError> {
    let mut places: Vec<DVec3> = Vec::new();
    for p in zone.ceilings() {
        let far = |q: &DVec3| (*q - p).length() >= shape.pitch;
        if places.iter().all(far) {
            places.push(p);
        }
        if places.len() > MOST {
            return Err(PrintError::Places(MOST));
        }
    }
    let mut own = Grower {
        zone,
        shape,
        rules,
        out: Vec::new(),
        slender: 0,
    };
    let sink = 0.5 * zone.grid.frame.cell;
    let mut tips: Vec<Tip> = Vec::new();
    for p in places {
        // It ends the gap below what it holds, or a little inside it.
        let (from, down) = match rules.above > 0.0 {
            true => (
                p - DVec3::Z * (rules.above + 0.5 * shape.neck).min(p.z),
                rules.above,
            ),
            false => (p + DVec3::Z * sink, 0.0),
        };
        let long = (down + shape.neck_height).min(p.z);
        let at = p - DVec3::Z * long;
        let radius = [0.5 * shape.neck, own.radius(1)];
        own.put(from, at, radius);
        tips.push(Tip { at, carries: 1 });
    }
    // The highest goes on first: what it joins is still to come.
    while !tips.is_empty() {
        let top = (0..tips.len()).fold(0, |m, i| if tips[i].at.z > tips[m].at.z { i } else { m });
        let tip = tips.swap_remove(top);
        let mut near: Vec<(usize, DVec3)> = (tips.iter().enumerate())
            .map(|(i, t)| (i, meeting(tip.at, t.at)))
            .filter(|(_, m)| m.z > 2.0 * shape.thick)
            .collect();
        near.sort_by(|a, b| b.1.z.total_cmp(&a.1.z));
        let joined = near.into_iter().take(8).find(|(i, m)| {
            let other = tips[*i];
            let radius = own.radius(tip.carries + other.carries);
            own.clear(tip.at, *m, radius)
                && own.clear(other.at, *m, radius)
                && own.may_stand(*m, radius)
        });
        match joined {
            Some((i, m)) => {
                let other = tips.swap_remove(i);
                let carries = tip.carries + other.carries;
                let thick = own.radius(carries);
                for t in [tip, other] {
                    if (t.at - m).length() > 1e-9 {
                        own.put(t.at, m, [own.radius(t.carries), thick]);
                    }
                }
                tips.push(Tip { at: m, carries });
            }
            None => own.stand(tip),
        }
    }
    Ok((own.out, own.slender))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_branches_meet_below_and_between_them() {
        let m = meeting(DVec3::new(0.0, 0.0, 10.0), DVec3::new(4.0, 0.0, 10.0));
        assert!((m - DVec3::new(2.0, 0.0, 8.0)).length() < 1e-12);
        // The higher one has more way to go sideways.
        let m = meeting(DVec3::new(0.0, 0.0, 12.0), DVec3::new(4.0, 0.0, 10.0));
        assert!((m - DVec3::new(3.0, 0.0, 9.0)).length() < 1e-12);
        // Far below, it is reached itself.
        let low = DVec3::new(1.0, 0.0, 2.0);
        assert_eq!(meeting(low, DVec3::new(0.0, 0.0, 12.0)), low);
    }
}
