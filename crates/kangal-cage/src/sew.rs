// SPDX-License-Identifier: AGPL-3.0-or-later
//! The patches as one body (docs/design/cage.md §4). Which edges are one is
//! known by the numbers of their points, not looked for by distance; where a
//! large patch meets small ones its side is one edge for each of them.

use crate::cage::{key, CageError};
use crate::mesh::Names;
use crate::net::Unit;
use glam::{DVec2, DVec3};
use kangal_geom::brep::{CoEdge, EdgeId, Solid};
use kangal_geom::bspline::{BsplineCurve, BsplineSurface};
use kangal_geom::check::{check_sheet, said};
use kangal_geom::curve::{Curve, Line};
use kangal_geom::geom::Plane;
use kangal_geom::surface::Surface;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A B-spline face over a rectangle.
pub(crate) struct Patch {
    pub surface: BsplineSurface,
    /// Its sides at v = 0, u = end, v = end, u = 0, as the face runs.
    pub sides: [Vec<Unit>; 4],
    pub owner: u32,
}

/// A stretch of a sharp line: from point to point, and the points of a cubic.
type Stretch = (usize, usize, [DVec3; 4]);

/// A plane face and its loops.
pub(crate) struct Flat {
    pub plane: Plane,
    pub loops: Vec<Vec<Stretch>>,
    pub owner: u32,
}

#[derive(Default)]
pub(crate) struct Sewing {
    patches: Vec<Patch>,
    flats: Vec<Flat>,
    places: HashMap<usize, DVec3>,
}

pub(crate) struct Sewn {
    pub sheet: Solid,
    pub owners: Vec<[u32; 2]>,
    pub angle: f64,
}

/// A piece of a side that nothing parts further.
#[derive(Clone, Copy)]
struct Leaf {
    from: usize,
    to: usize,
    at: [f64; 2],
    is_sharp: bool,
}

/// Where a patch lies along an edge: from its start to its end.
struct Along {
    patch: usize,
    uv: [DVec2; 2],
}

/// Shares of an edge at which the angle over it is read.
const LOOKS: [f64; 3] = [0.25, 0.5, 0.75];
/// Points off a straight line by less than this part of its length are on it.
const STRAIGHT: f64 = 1e-10;

impl Sewing {
    pub fn place(&mut self, id: usize, at: DVec3) {
        self.places.entry(id).or_insert(at);
    }

    pub fn add_patch(&mut self, patch: Patch) {
        self.patches.push(patch);
    }

    pub fn add_flat(&mut self, flat: Flat) {
        for (a, b, line) in flat.loops.iter().flatten() {
            self.place(*a, line[0]);
            self.place(*b, line[3]);
        }
        self.flats.push(flat);
    }

    pub fn sewn(self, names: &Names) -> Result<Sewn, CageError> {
        let units = self.patches.iter().flat_map(|p| p.sides.iter().flatten());
        let flat = self.flats.iter().flat_map(|f| f.loops.iter().flatten());
        let used: HashSet<[usize; 2]> = (units.map(|u| key(u.from, u.to)))
            .chain(flat.map(|(a, b, _)| key(*a, *b)))
            .collect();
        let sides: Vec<[Vec<Leaf>; 4]> = (self.patches.iter())
            .map(|p| {
                p.sides.each_ref().map(|side| {
                    let mut out = Vec::new();
                    for u in side {
                        parted(names, &used, leaf(u), &mut out);
                    }
                    out
                })
            })
            .collect();
        let loops: Vec<Vec<Vec<(Leaf, [DVec3; 4])>>> = (self.flats.iter())
            .map(|f| f.loops.iter().map(|l| pieces(names, &used, l)).collect())
            .collect();

        // The points an edge must end at: corners of patches, points where
        // three edges meet, and bends of lines no patch has.
        let on_patch: HashSet<[usize; 2]> = (sides.iter().flatten().flatten())
            .map(|l| key(l.from, l.to))
            .collect();
        let mut ends: HashSet<usize> = (sides.iter().flatten())
            .filter_map(|side| side.first().map(|l| l.from))
            .collect();
        let mut at: HashMap<usize, HashSet<usize>> = HashMap::new();
        let mut bare: HashMap<usize, Vec<DVec3>> = HashMap::new();
        let lines = loops.iter().flatten().flatten();
        for (l, line) in lines.clone() {
            if !on_patch.contains(&key(l.from, l.to)) {
                let way = (line[3] - line[0]).normalize_or_zero();
                let is_straight = straight(line);
                for p in [l.from, l.to] {
                    bare.entry(p).or_default().push(way);
                    if !is_straight {
                        ends.insert(p);
                    }
                }
            }
        }
        for l in sides.iter().flatten().flatten().chain(lines.map(|x| &x.0)) {
            at.entry(l.from).or_default().insert(l.to);
            at.entry(l.to).or_default().insert(l.from);
        }
        ends.extend(at.iter().filter(|(_, n)| n.len() != 2).map(|(p, _)| *p));
        for (p, ways) in &bare {
            let one = |w: &DVec3| w.cross(ways[0]).length() < 1e-9;
            // With another edge that has a patch, or a turn.
            if ways.len() % 2 == 1 || !ways.iter().all(one) {
                ends.insert(*p);
            }
        }

        let mut work = Work {
            solid: Solid::default(),
            vertices: HashMap::new(),
            edges: HashMap::new(),
            places: &self.places,
            along: Vec::new(),
        };
        let mut faces = Vec::new();
        let mut owners = Vec::new();
        let mut counts: HashMap<u32, u32> = HashMap::new();
        let mut number = |owner: u32| {
            let n = counts.entry(owner).or_insert(0);
            *n += 1;
            [owner, *n - 1]
        };
        for (k, (p, own)) in self.patches.iter().zip(&sides).enumerate() {
            let mut run = Vec::new();
            for (s, side) in own.iter().enumerate() {
                for chain in side.chunk_by(|_, b| !ends.contains(&b.from)) {
                    run.push(work.on_patch(k, p, s, chain)?);
                }
            }
            let surface = Surface::Bspline(Arc::new(p.surface.clone()));
            faces.push(work.solid.add_face(surface, false, vec![run]));
            owners.push(number(p.owner));
        }
        for (f, own) in self.flats.iter().zip(&loops) {
            // The outer loop first: it runs round the most, holes run back.
            let area = |l: &Vec<(Leaf, [DVec3; 4])>| -> f64 {
                let steps = l.iter().flat_map(|x| x.1.windows(2));
                let half = steps.map(|p| (p[0] - f.plane.origin).cross(p[1] - f.plane.origin));
                half.sum::<DVec3>().dot(f.plane.normal())
            };
            let mut own: Vec<_> = own.iter().collect();
            own.sort_by(|a, b| area(b).total_cmp(&area(a)));
            let mut runs = Vec::new();
            for l in own {
                // Begun at the end of an edge.
                let first = l.iter().position(|x| ends.contains(&x.0.from));
                let first = first.ok_or(CageError::Loop)?;
                let turned: Vec<_> = l[first..].iter().chain(&l[..first]).copied().collect();
                let mut run = Vec::new();
                for chain in turned.chunk_by(|_, b| !ends.contains(&b.0.from)) {
                    run.push(work.on_flat(chain)?);
                }
                runs.push(run);
            }
            faces.push(work.solid.add_face(Surface::Plane(f.plane), false, runs));
            owners.push(number(f.owner));
        }
        let angle = work.angle(&self.patches);
        let mut solid = work.solid;
        solid.add_lump(faces);
        let sheet = solid.into_sheet();
        check_sheet(&sheet).map_err(|d| CageError::Sheet(said(&d)))?;
        Ok(Sewn {
            sheet,
            owners,
            angle,
        })
    }
}

fn leaf(u: &Unit) -> Leaf {
    Leaf {
        from: u.from,
        to: u.to,
        at: u.at,
        is_sharp: u.is_sharp,
    }
}

/// Is the edge parted for finer patches?
fn is_parted(names: &Names, used: &HashSet<[usize; 2]>, a: usize, b: usize) -> Option<usize> {
    let m = names.middle(a, b)?;
    [a, b]
        .iter()
        .any(|p| used.contains(&key(*p, m)) || is_parted(names, used, *p, m).is_some())
        .then_some(m)
}

/// The stretch in as many pieces as the finest side has.
fn parted(names: &Names, used: &HashSet<[usize; 2]>, l: Leaf, out: &mut Vec<Leaf>) {
    match is_parted(names, used, l.from, l.to) {
        None => out.push(l),
        Some(m) => {
            let half = 0.5 * (l.at[0] + l.at[1]);
            let first = Leaf {
                to: m,
                at: [l.at[0], half],
                ..l
            };
            let second = Leaf {
                from: m,
                at: [half, l.at[1]],
                ..l
            };
            parted(names, used, first, out);
            parted(names, used, second, out);
        }
    }
}

/// The same of a loop of lines, each piece with its own points.
fn pieces(names: &Names, used: &HashSet<[usize; 2]>, run: &[Stretch]) -> Vec<(Leaf, [DVec3; 4])> {
    let mut out = Vec::new();
    for (from, to, line) in run {
        let mut own = Vec::new();
        let whole = Leaf {
            from: *from,
            to: *to,
            at: [0.0, 1.0],
            is_sharp: true,
        };
        parted(names, used, whole, &mut own);
        out.extend(own.into_iter().map(|l| (l, cut(line, l.at))));
    }
    out
}

/// The points of a cubic between two of its parameters.
fn cut(p: &[DVec3; 4], [a, b]: [f64; 2]) -> [DVec3; 4] {
    // The value with each of the three steps at its own parameter.
    let at = |t: [f64; 3]| {
        let mut q = *p;
        for (k, t) in t.into_iter().enumerate() {
            for i in 0..3 - k {
                q[i] = q[i].lerp(q[i + 1], t);
            }
        }
        q[0]
    };
    [at([a, a, a]), at([a, a, b]), at([a, b, b]), at([b, b, b])]
}

fn straight(p: &[DVec3; 4]) -> bool {
    let way = p[3] - p[0];
    let off = |q: &DVec3| (*q - p[0]).cross(way).length();
    way.length() > 0.0
        && p[1..3]
            .iter()
            .all(|q| off(q) <= STRAIGHT * way.length_squared())
}

struct Work<'a> {
    solid: Solid,
    vertices: HashMap<usize, usize>,
    /// The edge that begins with this stretch, and whether it runs that way.
    edges: HashMap<(usize, usize), (EdgeId, bool)>,
    places: &'a HashMap<usize, DVec3>,
    /// The patches at each edge; `None` where the skin is sharp.
    along: Vec<Option<Vec<Along>>>,
}

impl Work<'_> {
    fn vertex(&mut self, id: usize) -> usize {
        let (solid, places) = (&mut self.solid, self.places);
        *(self.vertices.entry(id))
            .or_insert_with(|| solid.add_vertex(places.get(&id).copied().unwrap_or(DVec3::NAN)))
    }

    /// The edge that is there already along these pieces.
    fn there(&self, first: &Leaf) -> Option<CoEdge> {
        let (edge, forward) = self.edges.get(&(first.from, first.to))?;
        Some(if *forward {
            CoEdge::fwd(*edge)
        } else {
            CoEdge::rev(*edge)
        })
    }

    /// Adds the edge from the first piece to the last along `curve`; `back`:
    /// the curve runs against them.
    fn add(
        &mut self,
        [first, last]: [&Leaf; 2],
        curve: Curve,
        range: [f64; 2],
        back: bool,
    ) -> CoEdge {
        let (a, b) = (self.vertex(first.from), self.vertex(last.to));
        let ends = if back { [b, a] } else { [a, b] };
        let edge = self.solid.add_edge(curve, range, ends[0], ends[1], false);
        self.edges.insert((first.from, first.to), (edge, !back));
        self.edges.insert((last.to, last.from), (edge, back));
        self.along.push((!first.is_sharp).then(Vec::new));
        if back {
            CoEdge::rev(edge)
        } else {
            CoEdge::fwd(edge)
        }
    }

    /// The pieces of side `s` of patch `k` that make one edge.
    fn on_patch(
        &mut self,
        k: usize,
        p: &Patch,
        s: usize,
        chain: &[Leaf],
    ) -> Result<CoEdge, CageError> {
        let (first, last) = (&chain[0], &chain[chain.len() - 1]);
        let [t0, t1] = [first.at[0], last.at[1]];
        let [u, v] = p.surface.domain();
        // The side runs along `dir` at this value of the other parameter.
        let (dir, value) = [(0, v[0]), (1, u[1]), (0, v[1]), (1, u[0])][s];
        let uv = |t: f64| {
            if dir == 0 {
                DVec2::new(t, value)
            } else {
                DVec2::new(value, t)
            }
        };
        let edge = match self.there(first) {
            Some(edge) => edge,
            None => {
                let failed =
                    |e: kangal_geom::bspline::BsplineError| CageError::Sheet(e.to_string());
                let curve = p.surface.iso(1 - dir, value).map_err(failed)?;
                let range = [t0.min(t1), t0.max(t1)];
                let curve = if range == curve.domain() {
                    curve
                } else {
                    curve.segment(range[0], range[1]).map_err(failed)?
                };
                let range = curve.domain();
                self.add(
                    [first, last],
                    Curve::Bspline(Arc::new(curve)),
                    range,
                    t1 < t0,
                )
            }
        };
        if let Some(Some(along)) = self.along.get_mut(edge.edge) {
            let ways = if edge.reversed { [t1, t0] } else { [t0, t1] };
            along.push(Along {
                patch: k,
                uv: ways.map(uv),
            });
        }
        Ok(edge)
    }

    fn on_flat(&mut self, chain: &[(Leaf, [DVec3; 4])]) -> Result<CoEdge, CageError> {
        let (first, last) = (&chain[0], &chain[chain.len() - 1]);
        if let Some(edge) = self.there(&first.0) {
            return Ok(edge);
        }
        let ends = [&first.0, &last.0];
        let (a, b) = (first.1[0], last.1[3]);
        if chain.iter().all(|x| straight(&x.1)) {
            let line = Curve::Line(Line::through(a, b));
            return Ok(self.add(ends, line, [0.0, a.distance(b)], false));
        }
        let curve = BsplineCurve::bezier(first.1.to_vec(), None)
            .map_err(|e| CageError::Sheet(e.to_string()))?;
        let range = curve.domain();
        Ok(self.add(ends, Curve::Bspline(Arc::new(curve)), range, false))
    }

    /// The largest angle over an edge that is smooth.
    fn angle(&self, patches: &[Patch]) -> f64 {
        let mut most: f64 = 0.0;
        for along in self.along.iter().flatten() {
            let [a, b] = along.as_slice() else { continue };
            for share in LOOKS {
                let normal = |x: &Along| {
                    patches[x.patch]
                        .surface
                        .normal(x.uv[0].lerp(x.uv[1], share))
                };
                let (m, n) = (normal(a), normal(b));
                most = most.max(m.cross(n).length().atan2(m.dot(n)));
            }
        }
        most
    }
}
