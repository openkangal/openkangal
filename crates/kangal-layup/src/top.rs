// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smooth face over the plies (docs/design/composites.md, "Smooth top").
//!
//! The plies end in steps. The height of the face is the one that bends least
//! and stays within half a ply of them everywhere, so at every step it passes
//! through its middle. It is found on a net in the parameters of the skin, first
//! a coarse one, then finer ones, and read between the nodes as a cubic spline.

use crate::area::Area;
use crate::error::LayupError;
use crate::sample::Laid;
use glam::{DVec2, DVec3};
use kangal_composite::Kind;
use kangal_kernel::surface::Surface;

/// Cells of the finest net along the longer way.
const FINEST: usize = 128;
/// Rounds on each net at most.
const ROUNDS: usize = 400;
/// Over-relaxation.
const PUSH: f64 = 1.5;
const CLOSE: f64 = 0.01;

/// The heights over a skin of one face.
#[derive(Clone, Debug)]
pub struct Top {
    surface: Surface,
    low: DVec2,
    /// Of a cell.
    size: DVec2,
    /// Nodes each way.
    n: [usize; 2],
    heights: Vec<f64>,
    /// Is it laid against the normals of the sheet?
    against: bool,
    /// The farthest that the face lies off the plies, mm, and where.
    pub off: (f64, DVec3),
    /// Half of the thickest ply, mm: what it may be off.
    pub allowed: f64,
}

/// The parameters of a row of points without jumps over the seam.
fn unrolled(surface: &Surface, points: impl Iterator<Item = DVec3>) -> Vec<DVec2> {
    let domain = surface.domain();
    let mut out: Vec<DVec2> = Vec::new();
    for p in points {
        let mut uv = surface.project(p);
        if let Some(last) = out.last() {
            let near = |x: f64, to: f64, period: Option<f64>| match period {
                Some(t) => x - t * ((x - to) / t).round(),
                None => x,
            };
            uv.x = near(uv.x, last.x, domain.u_period);
            uv.y = near(uv.y, last.y, domain.v_period);
        }
        out.push(uv);
    }
    out
}

/// The nodes of a net with what is allowed at each.
struct Net {
    n: [usize; 2],
    /// One over the squares of the sizes of a cell.
    weight: DVec2,
    bounds: Vec<[f64; 2]>,
}

impl Net {
    /// Moves every node to where the bending is least, within its bounds; the
    /// largest move.
    fn round(&self, g: &mut [f64]) -> f64 {
        let [nx, ny] = self.n;
        let (a, b) = (self.weight.x, self.weight.y);
        let mixed = (2.0 * a * b).sqrt();
        let mut most = 0.0f64;
        for j in 0..ny {
            for i in 0..nx {
                let k = j * nx + i;
                let (mut slope, mut stiff) = (0.0, 0.0);
                // Second differences along one way that hold this node.
                let mut line = |at: usize, count: usize, stride: usize, w: f64| {
                    for (first, own) in [
                        (at.wrapping_sub(1), -2.0),
                        (at, 1.0),
                        (at.wrapping_sub(2), 1.0),
                    ] {
                        if first < count && first + 2 < count {
                            let o = k - at * stride + first * stride;
                            let bend = g[o] - 2.0 * g[o + stride] + g[o + 2 * stride];
                            slope += w * w * own * bend;
                            stiff += w * w * own * own;
                        }
                    }
                };
                line(i, nx, 1, a);
                line(j, ny, nx, b);
                for (ci, cj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (Some(x), Some(y)) = (i.checked_sub(ci), j.checked_sub(cj)) else {
                        continue;
                    };
                    if x + 1 < nx && y + 1 < ny {
                        let o = y * nx + x;
                        let twist = g[o] - g[o + 1] - g[o + nx] + g[o + nx + 1];
                        let sign = if ci == cj { 1.0 } else { -1.0 };
                        slope += mixed * mixed * sign * twist;
                        stiff += mixed * mixed;
                    }
                }
                if stiff > 0.0 {
                    let [low, high] = self.bounds[k];
                    let to = (g[k] - PUSH * slope / stiff).clamp(low, high);
                    most = most.max((to - g[k]).abs());
                    g[k] = to;
                }
            }
        }
        most
    }
}

impl Top {
    pub fn new(laid: &Laid) -> Result<Top, LayupError> {
        let skin = laid.skin;
        let Some((surface, _)) = skin.single() else {
            return Err(LayupError::Value(
                "the face over the plies is made for a surface of one face",
            ));
        };
        let whole = Area::whole(skin, CLOSE)?;
        let rim = whole.loops.iter().flat_map(|l| l.points());
        let rim = unrolled(surface, rim);
        let mut low = DVec2::INFINITY;
        let mut high = DVec2::NEG_INFINITY;
        for uv in &rim {
            (low, high) = (low.min(*uv), high.max(*uv));
        }
        let span = high - low;
        let domain = surface.domain();
        let round = |by: f64, period: Option<f64>| period.is_some_and(|t| by > 0.999 * t);
        if round(span.x, domain.u_period) || round(span.y, domain.v_period) {
            return Err(LayupError::Value(
                "the face over the plies is not made for a surface that closes round",
            ));
        }
        // Lengths of the two ways through the middle.
        let middle = 0.5 * (low + high);
        let length = |a: DVec2, b: DVec2| -> f64 {
            let at = |k: usize| surface.eval(a.lerp(b, k as f64 / 16.0));
            (0..16).map(|k| at(k).distance(at(k + 1))).sum()
        };
        let long = DVec2::new(
            length(DVec2::new(low.x, middle.y), DVec2::new(high.x, middle.y)),
            length(DVec2::new(middle.x, low.y), DVec2::new(middle.x, high.y)),
        );
        if !(long.min_element() > 0.0 && long.is_finite()) {
            return Err(LayupError::NoArea);
        }
        let layer = |p: &crate::zones::LaidPly| {
            let core = laid.materials.get(p.layer.material);
            match core.is_some_and(|m| m.kind == Kind::Core) {
                true => Ok(0.0),
                false => laid.height(p),
            }
        };
        let mut thickest = 0.0f64;
        for p in laid.plies {
            thickest = thickest.max(layer(p)?);
        }
        let allowed = 0.5 * thickest;
        // Cells about as long as wide, each way a power of two.
        let cells = |l: f64| -> usize {
            let wanted = FINEST as f64 * l / long.max_element();
            2usize.pow(wanted.log2().round().clamp(2.0, 7.0) as u32)
        };
        let finest = [cells(long.x), cells(long.y)];
        let levels = (finest[0].min(finest[1]) / 4).ilog2();
        let reach = CLOSE.max(1e-6 * long.max_element());
        let mut g: Vec<f64> = Vec::new();
        let mut n = [0, 0];
        let mut size = DVec2::ONE;
        for level in (0..=levels).rev() {
            let c = finest.map(|c| c >> level);
            let next = c.map(|c| c + 1);
            size = span / DVec2::new(c[0] as f64, c[1] as f64);
            let mut bounds = Vec::with_capacity(next[0] * next[1]);
            for j in 0..next[1] {
                for i in 0..next[0] {
                    let uv = low + size * DVec2::new(i as f64, j as f64);
                    let spot = skin.at(surface.eval(uv), None);
                    let edge = whole.nearest(spot.point, spot.normal);
                    let there = edge.is_some_and(|e| e.inside || e.distance <= reach);
                    bounds.push(match there {
                        true => {
                            let t = laid.sample_at(spot)?.thickness();
                            [t - allowed, t + allowed]
                        }
                        // Beyond the part nothing holds it.
                        false => [f64::NEG_INFINITY, f64::INFINITY],
                    });
                }
            }
            g = match g.is_empty() {
                true => {
                    let known: Vec<f64> = (bounds.iter())
                        .filter(|b| b[0].is_finite())
                        .map(|b| 0.5 * (b[0] + b[1]))
                        .collect();
                    let mean = known.iter().sum::<f64>() / known.len().max(1) as f64;
                    let own = |b: &[f64; 2]| match b[0].is_finite() {
                        true => 0.5 * (b[0] + b[1]),
                        false => mean,
                    };
                    bounds.iter().map(own).collect()
                }
                false => finer(&g, n),
            };
            n = next;
            for (v, b) in g.iter_mut().zip(&bounds) {
                *v = v.clamp(b[0], b[1]);
            }
            let cell = long / DVec2::new(c[0] as f64, c[1] as f64);
            let net = Net {
                n,
                // Against the smaller one, so that the numbers stay near 1.
                weight: DVec2::splat(cell.min_element().powi(2)) / (cell * cell),
                bounds,
            };
            for _ in 0..ROUNDS {
                if net.round(&mut g) < 0.001 * thickest || kangal_kernel::interrupt::stopped() {
                    break;
                }
            }
        }
        let mut out = Top {
            surface: surface.clone(),
            low,
            size,
            n,
            heights: g,
            against: skin.is_turned(),
            off: (0.0, DVec3::ZERO),
            allowed,
        };
        out.off = out.farthest(laid, &whole)?;
        Ok(out)
    }

    /// Asked in the middles of the cells.
    fn farthest(&self, laid: &Laid, whole: &Area) -> Result<(f64, DVec3), LayupError> {
        let mut out = (0.0, DVec3::ZERO);
        for j in 0..self.n[1] - 1 {
            for i in 0..self.n[0] - 1 {
                let uv = self.low + self.size * DVec2::new(i as f64 + 0.5, j as f64 + 0.5);
                let spot = laid.skin.at(self.surface.eval(uv), None);
                if !whole.contains(spot.point, spot.normal) {
                    continue;
                }
                let is = laid.sample_at(spot)?.thickness();
                let off = (self.height(spot.point) - is).abs();
                if off > out.0 {
                    out = (off, spot.point);
                }
            }
        }
        Ok(out)
    }

    /// Above the skin at the place of it nearest to `p`, mm.
    pub fn height(&self, p: DVec3) -> f64 {
        let domain = self.surface.domain();
        let mut uv = self.surface.project(p);
        let middle =
            self.low + 0.5 * self.size * DVec2::new((self.n[0] - 1) as f64, (self.n[1] - 1) as f64);
        if let Some(t) = domain.u_period {
            uv.x -= t * ((uv.x - middle.x) / t).round();
        }
        if let Some(t) = domain.v_period {
            uv.y -= t * ((uv.y - middle.y) / t).round();
        }
        let at = (uv - self.low) / self.size;
        let (i, wx) = cubic(at.x, self.n[0]);
        let (j, wy) = cubic(at.y, self.n[1]);
        let mut out = 0.0;
        for (b, wy) in wy.iter().enumerate() {
            for (a, wx) in wx.iter().enumerate() {
                out += wx * wy * self.node(i + a as isize - 1, j + b as isize - 1);
            }
        }
        out
    }

    /// Along the normal of the sheet, as an offset takes it.
    pub fn along_normal(&self, p: DVec3) -> f64 {
        match self.against {
            true => -self.height(p),
            false => self.height(p),
        }
    }

    /// The height of a node; beyond the net it goes on straight.
    fn node(&self, i: isize, j: isize) -> f64 {
        let last = self.n.map(|n| n as isize - 1);
        if i < 0 {
            return 2.0 * self.node(0, j) - self.node(-i, j);
        }
        if i > last[0] {
            return 2.0 * self.node(last[0], j) - self.node(2 * last[0] - i, j);
        }
        if j < 0 {
            return 2.0 * self.node(i, 0) - self.node(i, -j);
        }
        if j > last[1] {
            return 2.0 * self.node(i, last[1]) - self.node(i, 2 * last[1] - j);
        }
        self.heights[j as usize * self.n[0] + i as usize]
    }
}

/// The cell a place lies in and the weights of the even cubic spline there.
/// Straight runs come out as they are.
fn cubic(at: f64, n: usize) -> (isize, [f64; 4]) {
    let cell = at.floor().clamp(0.0, (n - 2) as f64);
    let t = (at - cell).clamp(0.0, 1.0);
    let s = 1.0 - t;
    let weights = [
        s * s * s / 6.0,
        (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0,
        (3.0 * s * s * s - 6.0 * s * s + 4.0) / 6.0,
        t * t * t / 6.0,
    ];
    (cell as isize, weights)
}

/// The heights on a net of twice as many cells.
fn finer(g: &[f64], n: [usize; 2]) -> Vec<f64> {
    let next = n.map(|n| 2 * (n - 1) + 1);
    let at = |i: usize, j: usize| g[j * n[0] + i];
    let mut out = Vec::with_capacity(next[0] * next[1]);
    for j in 0..next[1] {
        for i in 0..next[0] {
            let (a, b) = (i / 2, j / 2);
            let (c, d) = (i.div_ceil(2), j.div_ceil(2));
            out.push(0.25 * (at(a, b) + at(c, b) + at(a, d) + at(c, d)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rosette::Rosette;
    use crate::skin::Skin;
    use crate::test_skins::{carbon, close, cylinder, plate, rectangle, skin, v};
    use crate::zones::LaidPly;
    use kangal_composite::Layer;

    fn top(s: &Skin, areas: Vec<Area>) -> Top {
        let ply = |area| LaidPly {
            layer: Layer::new(0, 0.0),
            area,
        };
        let plies: Vec<LaidPly> = areas.into_iter().map(ply).collect();
        let laid = Laid {
            skin: s,
            plies: &plies,
            materials: &[carbon()],
            rosette: &Rosette::Direction(DVec3::X),
            cloths: &[],
            thicker_by_shear: false,
            slant: 0.0,
        };
        Top::new(&laid).unwrap()
    }

    #[test]
    fn plies_that_end_nowhere_are_followed_exactly() {
        for sheet in [plate(200.0, 100.0), cylinder(50.0, 2.0, 80.0)] {
            let s = skin(&sheet);
            let whole = Area::whole(&s, 0.01).unwrap();
            let own = top(&s, vec![whole.clone(), whole.clone()]);
            let at = whole.loops[0].sides[0].start();
            close(own.height(at), 0.5, 1e-9);
            close(own.off.0, 0.0, 1e-9);
        }
    }

    /// Ten plies of 0.25 that end 20 apart: the ramp through the middles of the
    /// steps, half a ply off at most.
    #[test]
    fn even_stairs_become_a_ramp() {
        let s = skin(&plate(200.0, 50.0));
        let areas = (1..=10).map(|n| rectangle(&s, [0.0, 20.0 * f64::from(n)], [0.0, 50.0]));
        let own = top(&s, areas.collect());
        close(own.allowed, 0.125, 1e-12);
        assert!(own.off.0 <= 0.125 + 0.02, "{:?}", own.off);
        for x in [40.0, 80.0, 100.0, 120.0, 160.0] {
            // 2.5 at the left end less 0.25 for 20, the middle of a step.
            let wanted = 0.25 * (10.5 - x / 20.0);
            close(own.height(v(x, 25.0, 0.0)), wanted, 0.03);
        }
    }

    #[test]
    fn a_tube_and_several_faces_are_refused() {
        let s = skin(&cylinder(50.0, std::f64::consts::TAU, 80.0));
        let whole = Area::whole(&s, 0.01).unwrap();
        let plies = [LaidPly {
            layer: Layer::new(0, 0.0),
            area: whole,
        }];
        let laid = Laid {
            skin: &s,
            plies: &plies,
            materials: &[carbon()],
            rosette: &Rosette::Direction(DVec3::Z),
            cloths: &[],
            thicker_by_shear: false,
            slant: 0.0,
        };
        assert!(Top::new(&laid).is_err());
    }
}
