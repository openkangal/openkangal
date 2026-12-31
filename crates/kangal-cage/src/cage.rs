// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cage: points, faces that run counter-clockwise seen from outside, and
//! how sharp an edge is.

use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

/// An edge at least this sharp stays a sharp line of the skin.
pub const ENDLESS: f64 = 5.0;
/// Faces of a cage at the most.
pub(crate) const MOST_FACES: usize = 20_000;
/// Corners of all its faces, and sharp edges: each corner becomes a face of its own.
const MOST_CORNERS: usize = 200_000;
/// A point lies no farther out than this, mm: what is worked out of it stays a number.
const FARTHEST: f64 = 1e9;
/// A cage smaller than this in every direction is a point, mm.
const SMALLEST: f64 = 1e-6;

/// A cage of faces with three or more corners each.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cage {
    pub points: Vec<DVec3>,
    /// The points of each face by number, all faces run the same way round.
    pub faces: Vec<Vec<u32>>,
    /// Edges that are not smooth.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub creases: Vec<Crease>,
    /// Points where a sharp line or a border has a corner of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<u32>,
}

/// An edge and how sharp it is: 0 smooth, up to [`ENDLESS`] rounded over less
/// and less of the faces beside it, from there on a sharp line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crease {
    pub edge: [u32; 2],
    pub sharp: f64,
}

/// Why something is no cage, or has no skin.
#[derive(Clone, Debug, PartialEq)]
pub enum CageError {
    Empty,
    /// A value that is no number, or outside its range.
    BadValue,
    /// This face has fewer than three points, one twice, or a point that does
    /// not exist.
    Face(usize),
    /// More than two faces at this edge, or two that run against each other.
    Edge([u32; 2]),
    /// The faces at this point do not lie round it in one fan.
    Point(u32),
    /// The faces picked say no direction, or hold every face of a closed cage.
    NoWay,
    /// Not what the command works on: a border, two loops of as many edges.
    Loop,
    /// The loop crosses itself or comes back the other way round.
    Crossing,
    /// The cage lies on both sides of its mirror.
    Across,
    /// It would take too many faces.
    TooFine,
    /// No place of the points was found that the skin goes through.
    NotThrough,
    /// The patches did not make a good sheet.
    Sheet(String),
}

impl fmt::Display for CageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CageError::Empty => write!(f, "the cage has no faces"),
            CageError::BadValue => write!(f, "a value is out of its range"),
            CageError::Face(k) => write!(f, "face {} is no face", k + 1),
            CageError::Edge([a, b]) => {
                write!(
                    f,
                    "the edge from point {} to {} has faces that do not go together",
                    a + 1,
                    b + 1
                )
            }
            CageError::Point(p) => write!(f, "the faces at point {} touch only there", p + 1),
            CageError::NoWay => write!(f, "the faces have no common direction"),
            CageError::Loop => write!(f, "no loops that go together"),
            CageError::Crossing => write!(f, "the loop crosses itself"),
            CageError::Across => write!(f, "the cage goes through its mirror plane"),
            CageError::TooFine => write!(f, "too many faces would be needed"),
            CageError::NotThrough => write!(f, "no skin through the points was found"),
            CageError::Sheet(why) => write!(f, "the patches make no sheet: {why}"),
        }
    }
}

impl std::error::Error for CageError {}

/// An edge by its points, the smaller number first.
pub(crate) fn key<T: Ord + Copy>(a: T, b: T) -> [T; 2] {
    [a.min(b), a.max(b)]
}

impl Cage {
    /// Does it name only points it has, each with a place? A file may say otherwise.
    /// Less than [`Cage::check`]: commands can still mend what else is wrong.
    pub(crate) fn has_its_points(&self) -> Result<(), CageError> {
        if self.faces.is_empty() {
            return Err(CageError::Empty);
        }
        let is_place = |p: &DVec3| p.is_finite() && p.abs().max_element() <= FARTHEST;
        // Without end is no number either: a sharp line that is not even counted down.
        let is_sharp = |c: &Crease| c.sharp.is_finite() && c.sharp >= 0.0;
        if !self.points.iter().all(is_place) || !self.creases.iter().all(is_sharp) {
            return Err(CageError::BadValue);
        }
        let n = self.points.len() as u32;
        let mut named = (self.creases.iter().flat_map(|c| &c.edge)).chain(&self.corners);
        if let Some(p) = named.find(|p| **p >= n) {
            return Err(CageError::Point(*p));
        }
        match (self.faces.iter()).position(|f| f.iter().any(|p| *p >= n)) {
            Some(k) => Err(CageError::Face(k)),
            None => Ok(()),
        }
    }

    /// Whether every rule holds: faces of three or more different points, two
    /// faces at an edge at the most, running against each other along it, and
    /// round each point one fan of faces.
    pub fn check(&self) -> Result<(), CageError> {
        self.has_its_points()?;
        let corners: usize = self.faces.iter().map(Vec::len).sum();
        if self.faces.len() > MOST_FACES || corners.max(self.creases.len()) > MOST_CORNERS {
            return Err(CageError::TooFine);
        }
        let mut used = self.faces.iter().flatten();
        let at = |p: &u32| self.points[*p as usize];
        let first = used.next().map_or(DVec3::ZERO, at);
        if used.all(|p| (at(p) - first).abs().max_element() < SMALLEST) {
            return Err(CageError::BadValue);
        }
        let mut ways: HashSet<[u32; 2]> = HashSet::new();
        for (k, f) in self.faces.iter().enumerate() {
            let own: HashSet<u32> = f.iter().copied().collect();
            if f.len() < 3 || own.len() != f.len() {
                return Err(CageError::Face(k));
            }
            for (a, b) in sides(f) {
                if !ways.insert([a, b]) {
                    return Err(CageError::Edge(key(a, b)));
                }
            }
        }
        // Round a point each face leads from the edge it comes by to the one
        // it leaves by: one chain, or one ring.
        let mut round: HashMap<u32, Vec<[u32; 2]>> = HashMap::new();
        for f in &self.faces {
            for k in 0..f.len() {
                let (before, after) = (f[(k + f.len() - 1) % f.len()], f[(k + 1) % f.len()]);
                round.entry(f[k]).or_default().push([after, before]);
            }
        }
        for (p, fan) in &round {
            let next: HashMap<u32, u32> = fan.iter().map(|[a, b]| (*a, *b)).collect();
            let ends: HashSet<u32> = fan.iter().map(|x| x[1]).collect();
            let starts: Vec<u32> = (fan.iter().map(|x| x[0]))
                .filter(|a| !ends.contains(a))
                .collect();
            let first = starts.first().copied().unwrap_or(fan[0][0]);
            let (mut at, mut seen) = (first, 0);
            while let Some(to) = next.get(&at) {
                seen += 1;
                at = *to;
                if at == first {
                    break;
                }
            }
            if seen != fan.len() {
                return Err(CageError::Point(*p));
            }
        }
        Ok(())
    }

    /// The edges, each once, the smaller number first, in a fixed order.
    pub fn edges(&self) -> Vec<[u32; 2]> {
        let all: BTreeMap<[u32; 2], ()> = (self.faces.iter())
            .flat_map(|f| sides(f).map(|(a, b)| (key(a, b), ())))
            .collect();
        all.into_keys().collect()
    }

    /// The faces at each side of an edge: that which runs from `a` to `b`, and
    /// the other.
    pub fn beside(&self, [a, b]: [u32; 2]) -> [Option<usize>; 2] {
        let runs = |a, b| {
            self.faces
                .iter()
                .position(|f| sides(f).any(|s| s == (a, b)))
        };
        [runs(a, b), runs(b, a)]
    }

    /// Has it no border?
    pub fn is_closed(&self) -> bool {
        let ways: HashSet<(u32, u32)> = self.faces.iter().flat_map(|f| sides(f)).collect();
        ways.iter().all(|(a, b)| ways.contains(&(*b, *a)))
    }

    /// The points of its border.
    pub fn border(&self) -> HashSet<u32> {
        let ways: HashSet<(u32, u32)> = self.faces.iter().flat_map(|f| sides(f)).collect();
        (ways.iter())
            .filter(|(a, b)| !ways.contains(&(*b, *a)))
            .flat_map(|(a, b)| [*a, *b])
            .collect()
    }

    /// How sharp an edge is; 0 for a smooth one.
    pub fn sharp(&self, edge: [u32; 2]) -> f64 {
        let edge = key(edge[0], edge[1]);
        let own = (self.creases.iter()).find(|c| key(c.edge[0], c.edge[1]) == edge);
        own.map_or(0.0, |c| c.sharp)
    }

    /// Makes an edge as sharp as `sharp` says.
    pub fn set_sharp(&mut self, edge: [u32; 2], sharp: f64) {
        let edge = key(edge[0], edge[1]);
        self.creases.retain(|c| key(c.edge[0], c.edge[1]) != edge);
        if sharp > 0.0 {
            let sharp = sharp.min(ENDLESS);
            self.creases.push(Crease { edge, sharp });
            self.creases.sort_by_key(|c| c.edge);
        }
    }

    /// The middle of a face.
    pub fn middle(&self, face: usize) -> DVec3 {
        let f = &self.faces[face];
        f.iter().map(|p| self.points[*p as usize]).sum::<DVec3>() / f.len() as f64
    }

    /// The area of a face as a vector along its outward normal.
    pub fn area(&self, face: usize) -> DVec3 {
        let f = &self.faces[face];
        let at = |k: usize| self.points[f[k % f.len()] as usize] - self.points[f[0] as usize];
        (0..f.len()).map(|k| at(k).cross(at(k + 1)) * 0.5).sum()
    }

    /// Points no face uses taken out; the others move up.
    pub(crate) fn tidy(mut self) -> Cage {
        let used: HashSet<u32> = self.faces.iter().flatten().copied().collect();
        let mut to = vec![u32::MAX; self.points.len()];
        let mut kept = Vec::with_capacity(used.len());
        for (k, p) in self.points.iter().enumerate() {
            if used.contains(&(k as u32)) {
                to[k] = kept.len() as u32;
                kept.push(*p);
            }
        }
        self.points = kept;
        self.faces
            .iter_mut()
            .flatten()
            .for_each(|p| *p = to[*p as usize]);
        self.renumbered(|p| Some(to[p as usize]).filter(|n| *n != u32::MAX))
    }

    /// Creases and corners with the new numbers of their points; those of an
    /// edge that is gone go.
    pub(crate) fn renumbered(mut self, to: impl Fn(u32) -> Option<u32>) -> Cage {
        let edges: HashSet<[u32; 2]> = self.edges().into_iter().collect();
        let mut creases: Vec<Crease> = Vec::new();
        for c in &self.creases {
            let (Some(a), Some(b)) = (to(c.edge[0]), to(c.edge[1])) else {
                continue;
            };
            let edge = key(a, b);
            if edges.contains(&edge) && creases.iter().all(|x| x.edge != edge) {
                creases.push(Crease { edge, ..*c });
            }
        }
        creases.sort_by_key(|c| c.edge);
        self.creases = creases;
        self.corners = self.corners.iter().filter_map(|p| to(*p)).collect();
        self.corners.sort_unstable();
        self.corners.dedup();
        self
    }
}

/// The sides of a face as it runs.
pub(crate) fn sides<T: Copy>(face: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    (0..face.len()).map(|k| (face[k], face[(k + 1) % face.len()]))
}
