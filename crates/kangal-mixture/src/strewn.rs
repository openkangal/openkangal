// SPDX-License-Identifier: AGPL-3.0-or-later
//! Balls or rods laid one by one at places by chance into a box of side 1 that
//! repeats, none touching another. They are what a cell on cubes is filled
//! with.

use crate::chance::Chance;
use std::f64::consts::PI;
use std::fmt;

/// A rod with round ends, or a ball: all places closer than `radius` to the
/// line from `middle - half` to `middle + half`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub middle: [f64; 3],
    pub half: [f64; 3],
    pub radius: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Strewn {
    pub pieces: Vec<Piece>,
    /// The parts that lie along x, y and z, as they came out.
    pub lie: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrewnError {
    /// No room was found for a piece.
    Full,
    /// Rods too long for so few of them.
    Long,
    /// Shares, lengths or directions that cannot be.
    Shape,
    Stopped,
}

impl fmt::Display for StrewnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            StrewnError::Full => {
                "laid by chance, so many pieces find no room without touching: take a smaller \
                 share or shorter rods"
            }
            StrewnError::Long => {
                "the rods are longer than the box they are laid into: take more or shorter ones"
            }
            StrewnError::Shape => "nothing can be laid with this share, length or direction",
            StrewnError::Stopped => "stopped",
        })
    }
}

impl std::error::Error for StrewnError {}

/// The least gap, in diameters.
const GAP: f64 = 0.05;
/// So many refusals in a row end the search.
const REFUSED: usize = 100_000;
/// Longer than this part of the box a rod would nearly meet itself.
const LONGEST: f64 = 0.8;
/// The parts that lie along the axes are met to this.
const MET: f64 = 0.02;

type Point = [f64; 3];

fn dot(a: &Point, b: &Point) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn plus(a: &Point, by: f64, b: &Point) -> Point {
    [0, 1, 2].map(|i| a[i] + by * b[i])
}

/// The distance squared between the lines `±a` round 0 and `±b` round
/// `middle` (Ericson, "Real-Time Collision Detection", 5.1.9).
fn apart(a: &Point, middle: &Point, b: &Point) -> f64 {
    // Points s a and middle + t b with s, t from -1 to 1.
    let (aa, bb, ab) = (dot(a, a), dot(b, b), dot(a, b));
    let (am, bm) = (dot(a, middle), dot(b, middle));
    let clamp = |v: f64| v.clamp(-1.0, 1.0);
    let whole = aa * bb - ab * ab;
    let mut s = match whole > 1e-12 * aa * bb {
        true => clamp((am * bb - ab * bm) / whole),
        false => 0.0,
    };
    let t = if bb > 0.0 { (s * ab - bm) / bb } else { 0.0 };
    let t = clamp(t);
    if aa > 0.0 {
        s = clamp((am + t * ab) / aa);
    }
    let between = plus(&plus(middle, t, b), -s, a);
    dot(&between, &between)
}

/// Directions whose parts along the axes are `lie`, `count` of them.
fn directions(lie: [f64; 3], count: usize, chance: &mut Chance) -> Option<Vec<Point>> {
    let drawn: Vec<Point> = (0..count)
        .map(|_| [0; 3].map(|_| chance.normal()))
        .collect();
    let mut by = lie.map(f64::sqrt);
    for _ in 0..200 {
        let own = drawn.iter().map(|d| {
            let d = [0, 1, 2].map(|i| d[i] * by[i]);
            let long = dot(&d, &d).sqrt();
            d.map(|v| v / long)
        });
        let own: Vec<Point> = own.collect();
        let found = parts(&own);
        if (0..3).all(|i| (found[i] - lie[i]).abs() <= 0.5 * MET) {
            return Some(own);
        }
        for i in (0..3).filter(|i| lie[*i] > 0.0) {
            by[i] *= (lie[i] / found[i].max(1e-9)).sqrt();
        }
    }
    None
}

fn parts(all: &[Point]) -> Point {
    let count = all.len().max(1) as f64;
    [0, 1, 2].map(|i| all.iter().map(|d| d[i] * d[i]).sum::<f64>() / count)
}

impl Strewn {
    /// `count` balls (`slender` 1) or rods that fill the part `share` of the
    /// box, the rods lying along the axes by the parts `lie`.
    pub fn new(
        count: usize,
        share: f64,
        slender: f64,
        lie: [f64; 3],
        seed: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Strewn, StrewnError> {
        let is_sound = share > 0.0 && share < 1.0 && slender >= 1.0 && slender.is_finite();
        let whole: f64 = lie.iter().sum();
        let lies = lie.iter().all(|v| *v >= 0.0) && (whole - 1.0).abs() < 1e-6;
        if !is_sound || !lies || count == 0 {
            return Err(StrewnError::Shape);
        }
        // A ball and the rod between its halves.
        let of_one = PI / 6.0 + 0.25 * PI * (slender - 1.0);
        let across = (share / (count as f64 * of_one)).cbrt();
        if slender * across > LONGEST {
            return Err(StrewnError::Long);
        }
        let mut chance = Chance::new(seed);
        let ways = match slender > 1.0 {
            true => directions(lie, count, &mut chance).ok_or(StrewnError::Shape)?,
            false => vec![[0.0; 3]; count],
        };
        let half = 0.5 * (slender - 1.0) * across;
        let least = ((1.0 + GAP) * across).powi(2);
        let mut pieces: Vec<Piece> = Vec::with_capacity(count);
        let mut refused = 0;
        for way in &ways {
            let half = way.map(|v| v * half);
            loop {
                if refused % 256 == 0 && stopped() {
                    return Err(StrewnError::Stopped);
                }
                let middle = [0; 3].map(|_| chance.part());
                let is_free = pieces.iter().all(|p| {
                    let off = [0, 1, 2].map(|i| {
                        let d = p.middle[i] - middle[i];
                        d - d.round()
                    });
                    // With its twins in the boxes around.
                    (0..27).all(|n| {
                        let to = [n % 3, n / 3 % 3, n / 9];
                        let other = [0, 1, 2].map(|i| off[i] + f64::from(to[i]) - 1.0);
                        apart(&half, &other, &p.half) >= least
                    })
                });
                if is_free {
                    pieces.push(Piece {
                        middle,
                        half,
                        radius: 0.5 * across,
                    });
                    refused = 0;
                    break;
                }
                refused += 1;
                if refused >= REFUSED {
                    return Err(StrewnError::Full);
                }
            }
        }
        let lie = match slender > 1.0 {
            true => parts(&ways),
            false => [1.0 / 3.0; 3],
        };
        Ok(Strewn { pieces, lie })
    }

    /// How much of each of `n` by `n` by `n` cubes of the box they fill, x
    /// first, then y, then z.
    pub fn shares(&self, n: usize) -> Vec<f32> {
        let cube = 1.0 / n as f64;
        let mut out = vec![0f32; n * n * n];
        for p in &self.pieces {
            let reach = [0, 1, 2].map(|i| p.half[i].abs() + p.radius + cube);
            let from = [0, 1, 2].map(|i| ((p.middle[i] - reach[i]) / cube).floor() as i64);
            let to = [0, 1, 2].map(|i| ((p.middle[i] + reach[i]) / cube).ceil() as i64);
            let long = dot(&p.half, &p.half);
            for k in from[2]..to[2] {
                for j in from[1]..to[1] {
                    for i in from[0]..to[0] {
                        let at = [i, j, k].map(|v| (v as f64 + 0.5) * cube);
                        let off = plus(&at, -1.0, &p.middle);
                        let t = match long > 0.0 {
                            true => (dot(&off, &p.half) / long).clamp(-1.0, 1.0),
                            false => 0.0,
                        };
                        let away = plus(&off, -t, &p.half);
                        let deep = p.radius - dot(&away, &away).sqrt();
                        // A flat side passes the cube.
                        let part = (0.5 + deep / cube).clamp(0.0, 1.0) as f32;
                        let own = [i, j, k].map(|v| v.rem_euclid(n as i64) as usize);
                        let at = own[0] + n * (own[1] + n * own[2]);
                        out[at] = out[at].max(part);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never() -> bool {
        false
    }

    const EVERY: [f64; 3] = [1.0 / 3.0; 3];

    #[test]
    fn lines_know_how_far_they_are_apart() {
        let (a, b) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert!((apart(&a, &[0.0, 0.0, 2.0], &b) - 4.0).abs() < 1e-12);
        // Beside the end of one, and end to end along one line.
        assert!((apart(&a, &[4.0, 0.0, 0.0], &b) - 9.0).abs() < 1e-12);
        assert!((apart(&a, &[5.0, 0.0, 0.0], &a) - 9.0).abs() < 1e-12);
        assert!((apart(&a, &[0.5, 0.0, 3.0], &a) - 9.0).abs() < 1e-12);
        let ball = [0.0; 3];
        assert!((apart(&ball, &[3.0, 0.0, 4.0], &ball) - 25.0).abs() < 1e-12);
        assert!((apart(&a, &[3.0, 0.0, 0.0], &ball) - 4.0).abs() < 1e-12);
    }

    #[test]
    fn balls_fill_their_share_and_the_seed_brings_them_back() {
        let of = |seed| Strewn::new(20, 0.2, 1.0, EVERY, seed, &never).unwrap();
        let own = of(7);
        assert_eq!(own, of(7));
        assert_ne!(own, of(8));
        let all = own.shares(48);
        let share = all.iter().map(|v| f64::from(*v)).sum::<f64>() / all.len() as f64;
        assert!((share - 0.2).abs() < 0.004, "{share}");
    }

    #[test]
    fn rods_lie_as_they_are_told() {
        let lie = [0.7, 0.2, 0.1];
        let own = Strewn::new(40, 0.1, 4.0, lie, 3, &never).unwrap();
        for (got, want) in own.lie.iter().zip(lie) {
            assert!((got - want).abs() <= MET, "{:?}", own.lie);
        }
        let all = own.shares(48);
        let share = all.iter().map(|v| f64::from(*v)).sum::<f64>() / all.len() as f64;
        assert!((share - 0.1).abs() < 0.004, "{share}");
        let one = Strewn::new(20, 0.05, 3.0, [1.0, 0.0, 0.0], 3, &never).unwrap();
        assert!(one.pieces.iter().all(|p| p.half[1] == 0.0));
    }

    #[test]
    fn what_has_no_room_is_refused() {
        let of = |count, share, slender| Strewn::new(count, share, slender, EVERY, 1, &never);
        assert_eq!(of(4, 0.2, 10.0), Err(StrewnError::Long));
        assert_eq!(of(30, 0.6, 1.0), Err(StrewnError::Full));
        assert_eq!(of(4, 0.2, 0.5), Err(StrewnError::Shape));
    }
}
