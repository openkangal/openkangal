// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where grains enter with a flow: spread over the whole of each opening, as densely as the
//! fluid passes there (docs/design/flow-sprays.md, "Where they enter").

use super::super::near::Near;
use super::eddies::Chance;
use super::Tracks;
use crate::{Opening, Place};
use glam::{DVec2, DVec3};

/// How far inside the opening they begin, as a part of the way to the centre of the cell.
const INSIDE: f64 = 0.02;
/// Squares along each side of the net over an opening: more where fewer than `ENOUGH` of them
/// lie in the opening, as in a narrow ring.
const NETS: [usize; 3] = [128, 256, 512];
const ENOUGH: usize = 4000;
/// Places tried for one grain. Only those at the very edge fail.
const TRIES: usize = 30;
/// Keeps this row of chance apart from those of the ways and the sizes.
const OWN_ROW: u64 = 0x696E_6C65_7473;

/// An opening grains may enter by.
#[derive(Clone, Copy, Debug)]
pub struct Inlet<'a> {
    pub opening: &'a Opening,
    /// The fluid is made to enter it equally fast everywhere.
    pub even: bool,
}

/// Where grains begin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entered {
    pub starts: Vec<DVec3>,
    /// Of the fluid they come with, m³/s.
    pub volume: f64,
}

/// An opening with what enters by it.
struct Mouth<'a> {
    opening: &'a Opening,
    sides: [DVec3; 2],
    /// The rim in the plane.
    rim: Vec<Vec<DVec2>>,
    near: Near,
    /// Of each piece: how fast the fluid enters, m/s, and how far off the centre of its cell is.
    pieces: Vec<(f64, f64)>,
    /// m³/s
    volume: f64,
    /// In the middle of the piece by which the most enters.
    strongest: DVec3,
}

/// What enters by each square of a net over an opening, summed along its rows.
struct Net {
    low: DVec2,
    size: DVec2,
    along: usize,
    /// Up to and with each square, from the start of its row.
    squares: Vec<f64>,
    /// Up to and with each row.
    rows: Vec<f64>,
    /// How many squares fluid enters by.
    open: usize,
    /// Where there is the most room, and how much, m.
    roomiest: (f64, DVec3),
}

impl Tracks<'_> {
    /// Places for grains of these radii, m, each for the same part of what enters. A grain is
    /// nowhere nearer to the rim than its radius; one too large for the opening begins where
    /// there is the most room.
    pub fn entering(&self, inlets: &[Inlet], radii: &[f64], seed: u64) -> Entered {
        let mouths: Vec<Mouth> = inlets.iter().filter_map(|i| self.mouth(i)).collect();
        let volume: f64 = mouths.iter().map(|m| m.volume).sum();
        let mut starts = Vec::with_capacity(radii.len());
        let mut passed = 0.0;
        for (number, mouth) in mouths.iter().enumerate() {
            passed += mouth.volume;
            let last = match number + 1 == mouths.len() {
                true => radii.len(),
                false => (radii.len() as f64 * passed / volume).round() as usize,
            };
            let net = self.net(mouth);
            let mut chance = Chance::of(seed ^ OWN_ROW, number as u64);
            let from = [chance.part(), chance.part()];
            let own = radii.iter().enumerate().take(last).skip(starts.len());
            for (k, radius) in own {
                // Each grain has places of its own, so that one that does not fit moves no other.
                let places = (0..TRIES).map(|t| spread(from, k + t * radii.len()));
                starts.push(self.place(mouth, &net, *radius, places));
            }
        }
        Entered { starts, volume }
    }

    fn mouth<'a>(&self, inlet: &Inlet<'a>) -> Option<Mouth<'a>> {
        let o = inlet.opening;
        let place = Place::Opening(o.id);
        // Beside a wall the cell behind the opening is slower than what enters, the more so
        // the larger it is: where the speed was told, the cells are not asked.
        let told = (self.flow.opening(place))
            .filter(|v| inlet.even && v.area > 0.0)
            .map(|v| v.volume_flow / v.area);
        let (u, v) = o.outward.any_orthonormal_pair();
        let flat = |p: &DVec3| DVec2::new((*p - o.through).dot(u), (*p - o.through).dot(v));
        let (mut centres, mut pieces) = (Vec::new(), Vec::new());
        let (mut volume, mut most, mut strongest) = (0.0, 0.0, o.through);
        for b in self.mesh.bounds.iter().filter(|b| b.place == place) {
            let along = b.area.normalize_or_zero();
            let speed = told.unwrap_or_else(|| -self.flow.velocity[b.cell as usize].dot(along));
            let speed = speed.max(0.0);
            let centre = self.mesh.bound_centre(b);
            let deep = b.offset.dot(along).abs();
            let enters = speed * b.area.length();
            volume += enters;
            if enters > most {
                (most, strongest) = (enters, centre - along * (INSIDE * deep));
            }
            centres.push(centre);
            pieces.push((speed, deep));
        }
        (volume > 0.0).then(|| Mouth {
            opening: o,
            sides: [u, v],
            rim: (o.rim.iter())
                .map(|ring| ring.iter().map(flat).collect())
                .collect(),
            near: Near::new(centres),
            pieces,
            volume,
            strongest,
        })
    }

    /// The speed of what enters at a point of the plane, m/s, how far it is from the rim, and
    /// where a grain begins there; `None` outside the opening and where the cells do not reach:
    /// they end at flat pieces, a little inside a round wall.
    fn enters_at(&self, mouth: &Mouth, at: DVec2) -> Option<(f64, f64, DVec3)> {
        let room = mouth.room(at);
        if room <= 0.0 {
            return None;
        }
        let [u, v] = mouth.sides;
        let on = mouth.opening.through + u * at.x + v * at.y;
        let (speed, deep) = mouth.pieces[mouth.near.nearest(on)? as usize];
        let start = on - mouth.opening.outward * (INSIDE * deep);
        (speed > 0.0 && self.is_inside(start)).then_some((speed, room, start))
    }

    fn net(&self, mouth: &Mouth) -> Net {
        let mut net = self.net_of(mouth, NETS[0]);
        for along in &NETS[1..] {
            if net.open >= ENOUGH {
                break;
            }
            net = self.net_of(mouth, *along);
        }
        net
    }

    fn net_of(&self, mouth: &Mouth, along: usize) -> Net {
        let rim = || mouth.rim.iter().flatten();
        let low = rim().fold(DVec2::INFINITY, |a, p| a.min(*p));
        let high = rim().fold(DVec2::NEG_INFINITY, |a, p| a.max(*p));
        let mut net = Net {
            low,
            size: (high - low) / along as f64,
            along,
            squares: Vec::with_capacity(along * along),
            rows: Vec::with_capacity(along),
            open: 0,
            roomiest: (0.0, mouth.strongest),
        };
        let mut whole = 0.0;
        for j in 0..along {
            let mut row = 0.0;
            for i in 0..along {
                let middle = DVec2::new(i as f64 + 0.5, j as f64 + 0.5);
                if let Some((speed, room, start)) = self.enters_at(mouth, low + net.size * middle) {
                    row += speed;
                    net.open += 1;
                    if room > net.roomiest.0 {
                        net.roomiest = (room, start);
                    }
                }
                net.squares.push(row);
            }
            whole += row;
            net.rows.push(whole);
        }
        net
    }

    /// The first of these places a grain of this radius fits at.
    fn place(
        &self,
        mouth: &Mouth,
        net: &Net,
        radius: f64,
        places: impl Iterator<Item = [f64; 2]>,
    ) -> DVec3 {
        if net.open == 0 || net.roomiest.0 <= radius {
            return net.roomiest.1;
        }
        places
            .filter_map(|p| self.enters_at(mouth, net.at(p)))
            .find(|(_, room, _)| *room >= radius)
            .map_or(net.roomiest.1, |found| found.2)
    }
}

impl Net {
    /// Where so much of all enters in the rows below, and of its row before it. The place moves
    /// little when the flow changes little: grains and flow are computed by turns until both
    /// stand.
    fn at(&self, [below, before]: [f64; 2]) -> DVec2 {
        let (j, up) = passes(&self.rows, below);
        let (i, on) = passes(&self.squares[j * self.along..][..self.along], before);
        self.low + self.size * DVec2::new(i as f64 + on, j as f64 + up)
    }
}

/// The step of a growing sum in which this part of the whole is reached, and how far into it.
fn passes(sums: &[f64], part: f64) -> (usize, f64) {
    let wanted = part * sums[sums.len() - 1];
    let k = sums.partition_point(|s| *s < wanted).min(sums.len() - 1);
    let before = if k > 0 { sums[k - 1] } else { 0.0 };
    let own = (sums[k] - before).max(f64::MIN_POSITIVE);
    (k, ((wanted - before) / own).clamp(0.0, 1.0))
}

impl Mouth<'_> {
    /// How far a point of the plane is from the rim, m; negative outside. One ring inside
    /// another is a hole.
    fn room(&self, p: DVec2) -> f64 {
        let (mut inside, mut near) = (false, f64::INFINITY);
        for ring in &self.rim {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (a, b) = (*a - p, *b - p);
                let along = b - a;
                if (a.y > 0.0) != (b.y > 0.0) && a.x - a.y * along.x / along.y > 0.0 {
                    inside = !inside;
                }
                let part = -a.dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
                near = near.min((a + along * part.clamp(0.0, 1.0)).length());
            }
        }
        match inside {
            true => near,
            false => -near,
        }
    }
}

/// Pair `number` of a row that fills the square evenly from the first few on: steps by the
/// powers of the root of `x³ = x + 1` (additive recurrences after H. Weyl 1916). Drawn by
/// chance alone, 200 grains would leave gaps twice as wide.
fn spread(from: [f64; 2], number: usize) -> [f64; 2] {
    const ROOT: f64 = 1.324_717_957_244_746;
    let k = (number + 1) as f64;
    [
        (from[0] + k / ROOT).fract(),
        (from[1] + k / (ROOT * ROOT)).fract(),
    ]
}

#[cfg(test)]
#[path = "inlets_tests.rs"]
mod tests;
