// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ways a part, or the blank it comes out of, can be held while it is
//! milled, and what each keeps the tool from (docs/design/manufacturability.md,
//! "Holding").

use super::reach::FLOOR;
use crate::part::Part;
use crate::round::Hole;
use crate::shop::{Cutter, Limit, Shop};
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::surface::Surface;

/// Two faces are opposite within half a degree (cosine and sine).
const OPPOSITE: f64 = -0.999_96;
const SQUARE: f64 = 8.7e-3;
/// A jaw holds on to so much along it, or to the whole part.
const HELD: f64 = 20.0;
/// No more pairs of faces than this are tried for the vice, the largest first.
const PAIRS: usize = 8;
/// So many places are looked at for a clamp.
const PLACES: usize = 200;
/// Of the box of the part, so much lies on a sucker.
const SUCKED: f64 = 0.5;
/// A longer blank stands out of the jaws by this more, mm.
const CLEAR: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Vice,
    /// Clamps that press from above.
    Clamps,
    /// Screws through holes of the part.
    Screws,
    Sucker,
    Chuck,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Vice,
        Kind::Clamps,
        Kind::Screws,
        Kind::Sucker,
        Kind::Chuck,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Kind::Vice => "vice",
            Kind::Clamps => "clamps",
            Kind::Screws => "screws",
            Kind::Sucker => "sucker",
            Kind::Chuck => "chuck",
        }
    }
}

/// What the part may be held with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hold {
    /// Empty: how it is held is not looked at.
    pub kinds: Vec<Kind>,
    /// Faces nothing may touch.
    pub free: Vec<FaceId>,
    /// The blank may be longer, to be held by what is cut off later.
    pub longer: bool,
}

/// A piece of what holds the part, as a box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub middle: DVec3,
    pub axes: [DVec3; 3],
    pub half: [f64; 3],
}

impl Block {
    fn contains(&self, p: DVec3, ease: f64) -> bool {
        let d = p - self.middle;
        (0..3).all(|k| d.dot(self.axes[k]).abs() < self.half[k] - ease)
    }

    /// Does a tool with its end at `at` and its axis along `d` miss it, with
    /// all of its steps?
    pub fn misses(&self, at: DVec3, d: DVec3, cutter: &Cutter, ease: f64) -> bool {
        cutter.stations().all(|[from, radius]| {
            let start = at + d * from - self.middle;
            // The way of the axis through the box, grown by the radius.
            let (mut enters, mut leaves) = (0.0_f64, f64::INFINITY);
            for k in 0..3 {
                let along = self.axes[k].dot(d);
                let half = self.half[k] + radius * (1.0 - along * along).max(0.0).sqrt() - ease;
                let s = start.dot(self.axes[k]);
                if along.abs() < 1e-12 {
                    if s.abs() >= half {
                        return true;
                    }
                    continue;
                }
                let (a, b) = ((-half - s) / along, (half - s) / along);
                (enters, leaves) = (enters.max(a.min(b)), leaves.min(a.max(b)));
            }
            enters >= leaves
        })
    }

    /// Its edges, to draw it.
    pub fn edges(&self) -> Vec<[DVec3; 2]> {
        let corner = |bits: usize| {
            let side = |k: usize| if bits & (1 << k) != 0 { 1.0 } else { -1.0 };
            (0..3).fold(self.middle, |p, k| {
                p + self.axes[k] * (side(k) * self.half[k])
            })
        };
        let pairs = (0..8usize).flat_map(|c| (0..3).map(move |k| (c, c | 1 << k)));
        pairs
            .filter(|(a, b)| a != b)
            .map(|(a, b)| [corner(a), corner(b)])
            .collect()
    }
}

/// A way of holding it.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub kind: Kind,
    /// Towards the spindle.
    pub up: DVec3,
    /// It holds the blank and not the part.
    pub blank: bool,
    /// The faces of the part it touches.
    pub faces: Vec<FaceId>,
    pub blocks: Vec<Block>,
}

/// A flat face: its normal and how far it lies along that.
struct Flat {
    face: FaceId,
    n: DVec3,
    at: f64,
    area: f64,
}

struct Finder<'a> {
    part: &'a Part<'a>,
    shop: &'a Shop,
    hold: &'a Hold,
    flats: Vec<Flat>,
    holes: &'a [Hole],
}

/// All ways of holding the part with one of the directions `ups` up; that of
/// the blank is left out when the part is `begun`, on a lathe.
pub fn ways(
    part: &Part,
    holes: &[Hole],
    ups: &[DVec3],
    shop: &Shop,
    hold: &Hold,
    begun: bool,
) -> Vec<Held> {
    let flat = |face: FaceId| {
        let is_flat = matches!(part.solid.faces[face].surface, Surface::Plane(_));
        let s = part.on(face).first().filter(|_| is_flat)?;
        Some(Flat {
            face,
            n: s.n,
            at: s.n.dot(s.p),
            area: part.area(face),
        })
    };
    let own = Finder {
        part,
        shop,
        hold,
        flats: (0..part.solid.faces.len()).filter_map(flat).collect(),
        holes,
    };
    let mut out = Vec::new();
    for up in ups {
        for kind in &hold.kinds {
            if !begun {
                out.extend(own.blank(*kind, *up));
            }
            out.extend(match kind {
                Kind::Vice => own.vice(*up),
                Kind::Clamps => own.clamps(*up),
                Kind::Screws => own.screws(*up).into_iter().collect(),
                Kind::Sucker => own.sucker(*up).into_iter().collect(),
                Kind::Chuck => own.chuck(*up),
            });
        }
    }
    // Nothing touches a face that is to stay free, nor goes through the part.
    let ease = part.off() + 1e-6;
    let is_through = |h: &Held| {
        let inside = |b: &Block| part.spots.iter().any(|s| b.contains(s.p, ease));
        h.kind != Kind::Chuck && !h.blank && h.blocks.iter().any(inside)
    };
    out.retain(|h| !h.faces.iter().any(|f| hold.free.contains(f)) && !is_through(h));
    out
}

impl Finder<'_> {
    fn low(&self, up: DVec3) -> [f64; 2] {
        self.part.spans(&[up])[0]
    }

    fn held(&self, kind: Kind, up: DVec3, faces: Vec<FaceId>, blocks: Vec<Block>) -> Held {
        Held {
            kind,
            up,
            blank: false,
            faces,
            blocks,
        }
    }

    /// A jaw that presses against `at` from the side of `n`, its upper edge at
    /// the height `top`.
    fn jaw(&self, n: DVec3, up: DVec3, at: DVec3, top: f64) -> Block {
        let (deep, tall) = (self.shop.get(Limit::ViceJaw), 1e3);
        let middle = at + n * (0.5 * deep);
        Block {
            middle: middle + up * (top - 0.5 * tall - middle.dot(up)),
            axes: [n, up.cross(n), up],
            half: [
                0.5 * deep,
                0.5 * self.shop.get(Limit::ViceWidth),
                0.5 * tall,
            ],
        }
    }

    fn vice(&self, up: DVec3) -> Vec<Held> {
        let (opening, deep) = (
            self.shop.get(Limit::ViceOpening),
            self.shop.get(Limit::ViceDepth),
        );
        let mut pairs: Vec<(f64, &Flat, &Flat)> = Vec::new();
        for (i, a) in self.flats.iter().enumerate() {
            for b in &self.flats[i + 1..] {
                let wide = a.at + b.at;
                let fits = a.n.dot(b.n) < OPPOSITE && a.n.dot(up).abs() < SQUARE;
                if fits && wide > 1e-3 && wide <= opening {
                    pairs.push((a.area.min(b.area), a, b));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out = Vec::new();
        for (_, a, b) in pairs {
            let across = up.cross(a.n);
            let shared = |d: DVec3| {
                let [p, q] = [a.face, b.face].map(|f| self.part.reach(f, d));
                [p[0].max(q[0]), p[1].min(q[1])]
            };
            let ([low, high], [left, right]) = (shared(up), shared(across));
            let whole = self.part.spans(&[across])[0];
            let enough = HELD.min(0.99 * (whole[1] - whole[0]));
            if high - low < deep || right - left < enough {
                continue;
            }
            let middle = across * (0.5 * (left + right));
            let jaws = [a, b].map(|f| self.jaw(f.n, up, middle + f.n * f.at, low + deep));
            out.push(self.held(Kind::Vice, up, vec![a.face, b.face], jaws.to_vec()));
            if out.len() == PAIRS {
                break;
            }
        }
        out
    }

    /// The flat face the part stands on, with the largest area first.
    fn foot(&self, up: DVec3) -> Option<&Flat> {
        let low = self.low(up)[0];
        let own = self.flats.iter();
        let own = own.filter(|f| f.n.dot(up) < -FLOOR && (-f.at - low).abs() < 1e-3);
        own.max_by(|a, b| a.area.total_cmp(&b.area))
    }

    fn clamps(&self, up: DVec3) -> Vec<Held> {
        let Some(foot) = self.foot(up) else {
            return Vec::new();
        };
        let (place, tall) = (
            self.shop.get(Limit::ClampPlace),
            self.shop.get(Limit::ClampHeight),
        );
        let (x, y) = up.any_orthonormal_pair();
        let off = up * self.part.off().max(1e-4);
        let holds = |face: FaceId, p: DVec3| {
            let corners = [
                (1.0, 1.0),
                (1.0, -1.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
                (0.0, 0.0),
            ];
            corners.iter().all(|(a, b)| {
                let q = p + (x * *a + y * *b) * (0.5 * place) + off;
                let there = self.part.hit(q, -up);
                there.is_some_and(|(far, f)| f == face && far < 3.0 * off.length())
                    && self.part.open(q, up)
            })
        };
        let above: Vec<_> = self
            .part
            .spots
            .iter()
            .filter(|s| s.n.dot(up) > FLOOR)
            .collect();
        let skip = above.len().div_ceil(PLACES).max(1);
        let places: Vec<(FaceId, DVec3)> = (above.iter().step_by(skip))
            .filter(|s| holds(s.face, s.p))
            .map(|s| (s.face, s.p))
            .collect();
        let mut out: Vec<Held> = Vec::new();
        for along in [x, y] {
            let far = |a: &&(FaceId, DVec3), b: &&(FaceId, DVec3)| {
                a.1.dot(along).total_cmp(&b.1.dot(along))
            };
            let (Some(a), Some(b)) = (places.iter().min_by(far), places.iter().max_by(far)) else {
                break;
            };
            if (b.1 - a.1).dot(along) < 2.0 * place {
                continue;
            }
            let blocks = [a, b].map(|p| Block {
                middle: p.1 + up * (0.5 * tall),
                axes: [x, y, up],
                half: [0.5 * place, 0.5 * place, 0.5 * tall],
            });
            out.push(self.held(Kind::Clamps, up, vec![foot.face, a.0, b.0], blocks.to_vec()));
        }
        out
    }

    fn screws(&self, up: DVec3) -> Option<Held> {
        let foot = self.foot(up)?;
        let own = |h: &&Hole| h.open == [true; 2] && h.axis.dot(up).abs() > FLOOR;
        let holes: Vec<&Hole> = self.holes.iter().filter(own).collect();
        let mut best: Option<(f64, [&Hole; 2])> = None;
        for (i, a) in holes.iter().enumerate() {
            for b in &holes[i + 1..] {
                let far = (a.middle() - b.middle()).reject_from(up).length();
                if far > a.diameter + b.diameter && best.is_none_or(|b| far > b.0) {
                    best = Some((far, [a, b]));
                }
            }
        }
        let (_, pair) = best?;
        let (x, y) = up.any_orthonormal_pair();
        let head = |h: &Hole| {
            let end = if h.axis.dot(up) > 0.0 {
                h.ends[1]
            } else {
                h.ends[0]
            };
            Block {
                middle: end + up * (0.5 * h.diameter),
                axes: [x, y, up],
                half: [h.diameter, h.diameter, 0.5 * h.diameter],
            }
        };
        let mut faces = vec![foot.face];
        faces.extend(pair.iter().flat_map(|h| h.faces.iter().copied()));
        Some(self.held(Kind::Screws, up, faces, pair.map(head).to_vec()))
    }

    fn sucker(&self, up: DVec3) -> Option<Held> {
        let foot = self.foot(up)?;
        let (x, y) = up.any_orthonormal_pair();
        let size: f64 = (self.part.spans(&[x, y]).iter())
            .map(|s| s[1] - s[0])
            .product();
        let leaks = |h: &Hole| h.open == [true; 2] && h.axis.dot(up).abs() > FLOOR;
        let holds = foot.area >= SUCKED * size && !self.holes.iter().any(leaks);
        holds.then(|| self.held(Kind::Sucker, up, vec![foot.face], Vec::new()))
    }

    fn chuck(&self, up: DVec3) -> Vec<Held> {
        let grip = self.shop.get(Limit::ChuckGrip);
        let jaw = self.shop.get(Limit::ViceJaw);
        let (x, y) = up.any_orthonormal_pair();
        let own = |(face, f): (usize, &kangal_kernel::brep::Face)| {
            let Surface::Cylinder(c) = &f.surface else {
                return None;
            };
            let [low, high] = self.part.reach(face, up);
            let long = grip * 2.0 * c.radius;
            if f.reversed || c.frame.z.dot(up).abs() < FLOOR || high - low < long {
                return None;
            }
            // The jaws are round the part, and what lies behind them is shut.
            let (bottom, top) = (self.low(up)[0] - 1.0, low + long);
            let axis = c.frame.origin.reject_from(up);
            let half = c.radius + jaw;
            let block = Block {
                middle: axis + up * (0.5 * (bottom + top)),
                axes: [x, y, up],
                half: [half, half, 0.5 * (top - bottom)],
            };
            Some(self.held(Kind::Chuck, up, vec![face], vec![block]))
        };
        self.part
            .solid
            .faces
            .iter()
            .enumerate()
            .filter_map(own)
            .collect()
    }

    /// The box the part comes out of, held with `up` up.
    fn blank(&self, kind: Kind, up: DVec3) -> Vec<Held> {
        let axes = [DVec3::X, DVec3::Y, DVec3::Z];
        let Some(k) = axes.iter().position(|a| a.dot(up).abs() > FLOOR) else {
            return Vec::new();
        };
        let extra = DVec3::splat(self.shop.get(Limit::StockExtra));
        let (lo, hi) = (self.part.lo - extra, self.part.hi + extra);
        let (middle, half) = (0.5 * (lo + hi), 0.5 * (hi - lo));
        let low = middle.dot(up) - half[k];
        let sides = [axes[(k + 1) % 3], axes[(k + 2) % 3]];
        let of = |blocks: Vec<Block>| Held {
            blank: true,
            ..self.held(kind, up, Vec::new(), blocks)
        };
        let reach = |n: DVec3| half.dot(n.abs());
        let mut out = Vec::new();
        match kind {
            Kind::Vice => {
                let (opening, deep) = (
                    self.shop.get(Limit::ViceOpening),
                    self.shop.get(Limit::ViceDepth),
                );
                let fits = |n: &DVec3| 2.0 * reach(*n) <= opening;
                for n in sides.into_iter().filter(fits) {
                    let jaws = |top: f64| {
                        [n, -n]
                            .map(|n| self.jaw(n, up, middle + n * reach(n), top))
                            .to_vec()
                    };
                    if 2.0 * half[k] > deep {
                        out.push(of(jaws(low + deep)));
                    }
                    if self.hold.longer {
                        out.push(of(jaws(low - CLEAR)));
                    }
                }
            }
            // The blank stands out at both ends of its longer side, and is
            // held there.
            Kind::Clamps | Kind::Screws => {
                let (place, tall) = (
                    self.shop.get(Limit::ClampPlace),
                    self.shop.get(Limit::ClampHeight),
                );
                let n = if reach(sides[0]) >= reach(sides[1]) {
                    sides[0]
                } else {
                    sides[1]
                };
                let high = 2.0 * half[k] + tall;
                let end = |n: DVec3| {
                    let at = middle + n * (reach(n) + 0.5 * place);
                    Block {
                        middle: at + up * (0.5 * high - half[k]),
                        axes: [n, up.cross(n), up],
                        half: [0.5 * place, 0.5 * place, 0.5 * high],
                    }
                };
                out.push(of([n, -n].map(end).to_vec()));
            }
            // A plate that is sucked on, or a bar that stands out of the chuck
            // where that is all there is.
            Kind::Sucker => out
                .extend((reach(sides[0]).min(reach(sides[1])) >= half[k]).then(|| of(Vec::new()))),
            Kind::Chuck => out.extend((self.hold.kinds == [Kind::Chuck]).then(|| of(Vec::new()))),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_misses_a_block_beside_or_under_it() {
        let block = Block {
            middle: DVec3::ZERO,
            axes: [DVec3::X, DVec3::Y, DVec3::Z],
            half: [10.0, 10.0, 5.0],
        };
        let mill = Cutter {
            id: String::new(),
            steps: vec![[20.0, 8.0], [30.0, 40.0]],
        };
        let free = |x: f64, z: f64| block.misses(DVec3::new(x, 0.0, z), DVec3::Z, &mill, 1e-6);
        // Over it, however near; 4 beside it with the cutter, 20 with the
        // holder, which begins 20 over the tip.
        assert!(free(0.0, 5.0) && !free(0.0, 4.9));
        assert!(free(14.0, -10.0) && !free(13.9, -10.0));
        assert!(!free(14.0, -20.0) && free(30.0, -20.0));
        assert_eq!(block.edges().len(), 12);
    }
}
