// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which faces of a part a mesh can be swept between.
//!
//! One start, one end, and between them faces of four sides that reach from
//! the one to the other: chains over several faces, and several starts, are
//! not looked for (White and Tautges 2000 have the general case).

use glam::DVec3;
use kangal_geom::brep::{CoEdge, EdgeId, FaceId, Solid};
use kangal_geom::surface::Surface;

/// A face between start and end.
#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub face: FaceId,
    /// Its side on the start, as the loop of the start runs.
    pub low: CoEdge,
    /// Its side on the end, run the same way.
    pub high: CoEdge,
    /// From the first end of `low` to that of `high`, and at the last ends;
    /// the same edge when the face closes on itself.
    pub ups: [CoEdge; 2],
}

#[derive(Clone, Debug)]
pub(crate) struct Way {
    pub from: FaceId,
    pub to: FaceId,
    /// For each loop of the start its links in order.
    pub loops: Vec<Vec<Link>>,
}

impl Way {
    pub fn links(&self) -> impl Iterator<Item = &Link> {
        self.loops.iter().flatten()
    }

    /// The edges from start to end.
    pub fn ups(&self) -> impl Iterator<Item = EdgeId> + '_ {
        self.links().map(|l| l.ups[0].edge)
    }
}

fn other_way(c: CoEdge) -> CoEdge {
    CoEdge {
        edge: c.edge,
        reversed: !c.reversed,
    }
}

/// The way from `from`, or from the best face there is; else why not.
pub(crate) fn find(solid: &Solid, from: Option<FaceId>) -> Result<Way, String> {
    if solid.lumps.len() != 1 || solid.lumps[0].shells.len() != 1 {
        return Err("it is in several pieces or has a hollow without a way out".into());
    }
    if let Some(from) = from {
        if from >= solid.faces.len() {
            return Err("the face to start from is not on it".into());
        }
        return way(solid, from);
    }
    // Flat ones first, then the largest: few layers of many elements.
    let flat = |f: usize| matches!(solid.faces[f].surface, Surface::Plane(_));
    let mut all: Vec<(bool, f64, FaceId)> = (0..solid.faces.len())
        .map(|f| (flat(f), area(solid, f), f))
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    let mut first = None;
    for (_, _, f) in all {
        match way(solid, f) {
            Ok(way) => return Ok(way),
            Err(why) => {
                first.get_or_insert(why);
            }
        }
    }
    Err(first.unwrap_or_else(|| "it has no faces".into()))
}

fn way(solid: &Solid, from: FaceId) -> Result<Way, String> {
    let mut to = None;
    let mut taken = vec![false; solid.faces.len()];
    taken[from] = true;
    let mut loops = Vec::new();
    for own in &solid.faces[from].loops {
        let mut links = Vec::new();
        for &low in own {
            let (link, end) = link(solid, from, low)?;
            if std::mem::replace(&mut taken[link.face], true) {
                return Err(format!(
                    "face {} meets the start, face {from}, more than once",
                    link.face
                ));
            }
            match to {
                None => to = Some(end),
                Some(to) if to == end => {}
                Some(to) => {
                    return Err(format!(
                        "from face {from} it ends at two faces, face {to} and face {end}"
                    ))
                }
            }
            links.push(link);
        }
        loops.push(links);
    }
    let to = to.ok_or_else(|| format!("face {from} has no edges"))?;
    if std::mem::replace(&mut taken[to], true) {
        return Err(format!("from face {from} the way leads back to its side"));
    }
    if let Some(left) = taken.iter().position(|t| !t) {
        return Err(format!(
            "face {left} lies neither at the ends nor along the way from face {from}"
        ));
    }
    let sides = solid.faces[to].loops.iter().map(Vec::len).sum::<usize>();
    if solid.faces[to].loops.len() != loops.len() || sides != loops.iter().flatten().count() {
        return Err(format!("face {to} has other edges than face {from}"));
    }
    Ok(Way { from, to, loops })
}

/// The face beside the start at its side `low`, and the face at its far end.
fn link(solid: &Solid, from: FaceId, low: CoEdge) -> Result<(Link, FaceId), String> {
    let beside = |edge: EdgeId, not: FaceId| {
        let faces = solid.edge_faces(edge);
        faces.into_iter().find(|f| *f != not)
    };
    let edge = low.edge;
    let face = beside(edge, from)
        .filter(|_| !solid.edges[edge].seam)
        .ok_or_else(|| format!("face {from} closes on itself"))?;
    let step = || format!("face {face} does not go straight from face {from} to one across");
    let [own] = solid.faces[face].loops.as_slice() else {
        return Err(format!("face {face} beside the start has a hole"));
    };
    let &[a, b, c, d] = own.as_slice() else {
        return Err(step());
    };
    let sides = [a, b, c, d];
    let at = sides.iter().position(|s| s.edge == edge).ok_or_else(step)?;
    // Its loop runs along `low` against that of the start: then up at the
    // first end of `low`, along the far side the same way as `low`, and down
    // at the last end.
    let next = |k: usize| sides[(at + k) % 4];
    let (up, high, down) = (next(1), next(2), next(3));
    let is_line = |e: CoEdge| !solid.edges[e.edge].is_closed();
    if up.edge == edge || down.edge == edge || !is_line(up) || !is_line(down) {
        return Err(step());
    }
    let to = beside(high.edge, face).ok_or_else(step)?;
    let link = Link {
        face,
        low,
        high,
        ups: [up, other_way(down)],
    };
    Ok((link, to))
}

/// The area inside the edges of a face, taken as flat between them.
pub(crate) fn area(solid: &Solid, face: FaceId) -> f64 {
    const STEPS: usize = 32;
    let mut sum = DVec3::ZERO;
    for own in &solid.faces[face].loops {
        let points = own.iter().flat_map(|c| {
            let e = &solid.edges[c.edge];
            (0..STEPS).map(move |i| {
                let part = i as f64 / STEPS as f64;
                let part = if c.reversed { 1.0 - part } else { part };
                e.eval(e.t0 + (e.t1 - e.t0) * part)
            })
        });
        let points: Vec<DVec3> = points.collect();
        let Some(&origin) = points.first() else {
            continue;
        };
        for w in points.windows(2) {
            sum += 0.5 * (w[0] - origin).cross(w[1] - origin);
        }
    }
    sum.length()
}
