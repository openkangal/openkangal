// SPDX-License-Identifier: AGPL-3.0-or-later
//! As many of several rounds or chamfers as can be made together (docs/design/
//! fillet.md, "As many as go"). A unit is a chain of edges: it is made whole or
//! not at all. What the refusal names is left out first; where that does not
//! help, halves are tried. The count of tries is bounded, not their time: the
//! same part gives the same result on every machine.

use crate::boolean::BooleanError;
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::chamfer::ChamferError;
use crate::dressup::{local, propagate, uses};
use crate::fillet::FilletError;

/// How often a refusal is taken by its word before halves are tried.
const NAMED: usize = 3;
/// The most tries. Three bad units of forty take 24.
const MAX_TRIES: usize = 80;

/// Whom a refusal blames.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// The request itself: no part of it can be made either.
    All,
    Edge(EdgeId),
    Vertex(VertexId),
    Faces(Vec<FaceId>),
    /// It does not say.
    Nobody,
}

impl From<&FilletError> for Fault {
    fn from(e: &FilletError) -> Fault {
        match e {
            FilletError::Unsupported { edge, .. } | FilletError::Setback { edge, .. } => {
                Fault::Edge(*edge)
            }
            FilletError::UnsupportedVertex { vertex, .. } => Fault::Vertex(*vertex),
            FilletError::DoesNotFit { faces } => Fault::Faces(faces.clone()),
            FilletError::Boolean(BooleanError::Stopped) => Fault::All,
            FilletError::Boolean(_) | FilletError::InvalidResult(_) => Fault::Nobody,
            FilletError::NoEdges
            | FilletError::BadRadius
            | FilletError::BadShape
            | FilletError::BadSetback
            | FilletError::UnknownEdge(_)
            | FilletError::InvalidInput(_) => Fault::All,
        }
    }
}

impl From<&ChamferError> for Fault {
    fn from(e: &ChamferError) -> Fault {
        match e {
            ChamferError::Unsupported { edge, .. }
            | ChamferError::ReferenceNotAdjacent { edge, .. } => Fault::Edge(*edge),
            ChamferError::UnsupportedVertex { vertex, .. } => Fault::Vertex(*vertex),
            ChamferError::DoesNotFit { faces } => Fault::Faces(faces.clone()),
            ChamferError::Boolean(BooleanError::Stopped) => Fault::All,
            ChamferError::Boolean(_) | ChamferError::InvalidResult(_) => Fault::Nobody,
            ChamferError::NoEdges
            | ChamferError::BadValue(_)
            | ChamferError::UnknownEdge(_)
            | ChamferError::InvalidInput(_) => Fault::All,
        }
    }
}

/// The chains `edges` stand for, in their order: each edge with those that go
/// on tangentially, or alone with `minimal`.
pub fn units(solid: &Solid, edges: &[EdgeId], minimal: bool) -> Vec<Vec<EdgeId>> {
    let mut out: Vec<Vec<EdgeId>> = Vec::new();
    for &e in edges {
        if out.iter().any(|u| u.contains(&e)) {
            continue;
        }
        out.push(match minimal {
            true => vec![e],
            false => propagate(solid, &[e]),
        });
    }
    out
}

/// The unit of `set` that `fault` is about, when it is clear. Of several that
/// meet in a corner it is the last: what was picked first stays.
pub fn blamed(solid: &Solid, units: &[Vec<EdgeId>], fault: &Fault, set: &[usize]) -> Option<usize> {
    let meets = |&&u: &&usize| {
        units[u].iter().any(|&e| match fault {
            Fault::Edge(x) => e == *x,
            Fault::Vertex(v) => solid.edges[e].start == *v || solid.edges[e].end == *v,
            Fault::Faces(faces) => solid.edge_faces(e).iter().all(|f| faces.contains(f)),
            Fault::All | Fault::Nobody => false,
        })
    };
    let mut all = set.iter().filter(meets);
    match fault {
        Fault::Faces(_) => {
            let one = all.next();
            one.filter(|_| all.next().is_none()).copied()
        }
        _ => all.next_back().copied(),
    }
}

/// The edges at which the body has a visible crease, hollow ones first: the
/// smooth chains they leave are what the raised ones run along.
pub fn sharp_edges(solid: &Solid) -> Vec<EdgeId> {
    let creased = |&e: &EdgeId| crease(solid, e).is_some_and(|angle| angle.abs() > CREASE);
    let (hollow, raised): (Vec<_>, Vec<_>) = (0..solid.edges.len())
        .filter(creased)
        .partition(|&e| is_hollow(solid, e));
    hollow.into_iter().chain(raised).collect()
}

/// The smallest angle between two normals that is a crease, radians.
const CREASE: f64 = 0.5 * std::f64::consts::PI / 180.0;

/// Do the faces of edge `e` enclose air: the foot of a boss?
pub fn is_hollow(solid: &Solid, e: EdgeId) -> bool {
    crease(solid, e).is_some_and(|angle| angle < 0.0)
}

/// The angle between the normals in the middle of edge `e`, less than 0 at a
/// hollow edge. `None` where not two faces meet.
fn crease(solid: &Solid, e: EdgeId) -> Option<f64> {
    let edge = &solid.edges[e];
    let [(f, forward), (g, back)] = uses(solid, e)[..] else {
        return None;
    };
    if edge.seam || f == g {
        return None;
    }
    let t = 0.5 * (edge.t0 + edge.t1);
    let (p, along) = (edge.eval(t), edge.curve.d1(t).normalize_or_zero());
    let (a, _) = local(solid, f, forward, p, along);
    let (b, into) = local(solid, g, back, p, along);
    let angle = a.cross(b).length().atan2(a.dot(b));
    Some(if a.dot(into) > 0.0 { -angle } else { angle })
}

/// What was made of several units, and what was not.
#[derive(Clone, Debug)]
pub struct Partly<T, E> {
    pub made: T,
    /// The units that are made, in their order.
    pub taken: Vec<usize>,
    /// Each one left out, with why; `None`: it was not tried any more.
    pub left: Vec<(usize, Option<E>)>,
    pub tries: usize,
}

/// The tries so far.
struct Tries<'a, T, E> {
    make: &'a mut dyn FnMut(&[usize]) -> Result<T, E>,
    is_final: &'a dyn Fn(&E) -> bool,
    count: usize,
    refused: Vec<Vec<usize>>,
    best: Option<(Vec<usize>, T)>,
}

impl<T, E> Tries<'_, T, E> {
    /// Tries `set`. The outer error ends everything.
    fn go(&mut self, set: Vec<usize>) -> Result<Result<(), E>, E> {
        self.count += 1;
        match (self.make)(&set) {
            Ok(made) => {
                self.best = Some((set, made));
                Ok(Ok(()))
            }
            Err(e) if (self.is_final)(&e) => Err(e),
            Err(e) => {
                self.refused.push(set);
                Ok(Err(e))
            }
        }
    }

    fn with(&self, more: &[usize]) -> Vec<usize> {
        let done = self.best.iter().flat_map(|b| b.0.iter().copied());
        let mut set: Vec<usize> = done.chain(more.iter().copied()).collect();
        set.sort_unstable();
        set
    }
}

/// Makes as many of `n` units as go together, `make` being asked for sets of
/// them. `blame` says which unit of a refused set the refusal is about, if it
/// does; `is_final` whether it stands for every other set too. `Err`: none can
/// be made; why all together cannot.
pub fn as_many<T, E: Clone>(
    n: usize,
    make: &mut dyn FnMut(&[usize]) -> Result<T, E>,
    blame: &dyn Fn(&E, &[usize]) -> Option<usize>,
    is_final: &dyn Fn(&E) -> bool,
) -> Result<Partly<T, E>, E> {
    let mut tries = Tries {
        make,
        is_final,
        count: 0,
        refused: Vec::new(),
        best: None,
    };
    let all: Vec<usize> = (0..n).collect();
    let mut left: Vec<(usize, Option<E>)> = Vec::new();
    let refusal = tries.go(all.clone())?.err();
    if let Some(first) = &refusal {
        let (mut set, mut why) = (all.clone(), first.clone());
        for _ in 0..NAMED {
            let named = blame(&why, &set).filter(|u| set.contains(u));
            let Some(unit) = named.filter(|_| set.len() > 1) else {
                break;
            };
            set.retain(|&u| u != unit);
            left.push((unit, Some(why.clone())));
            match tries.go(set.clone())? {
                Ok(()) => break,
                Err(e) => why = e,
            }
        }
        if tries.best.is_none() {
            left.clear();
            halve(&mut tries, all, &mut left)?;
        }
        // One left out early may go with those that were made since.
        let mut changed = tries.best.is_some();
        while std::mem::take(&mut changed) {
            for k in (0..left.len()).rev() {
                let set = tries.with(&[left[k].0]);
                if tries.count >= MAX_TRIES || tries.refused.contains(&set) {
                    continue;
                }
                match tries.go(set)? {
                    Ok(()) => {
                        left.remove(k);
                        changed = true;
                    }
                    Err(e) => left[k].1 = Some(e),
                }
            }
        }
    }
    left.sort_by_key(|l| l.0);
    let count = tries.count;
    match (tries.best, refusal) {
        (Some((taken, made)), _) => Ok(Partly {
            made,
            taken,
            left,
            tries: count,
        }),
        (None, Some(first)) => Err(first),
        (None, None) => unreachable!("what was made is kept"),
    }
}

/// Adds the units of the refused set `all` in halves.
fn halve<T, E: Clone>(
    tries: &mut Tries<T, E>,
    all: Vec<usize>,
    left: &mut Vec<(usize, Option<E>)>,
) -> Result<(), E> {
    let split = |set: &[usize]| {
        let (a, b) = set.split_at(set.len() / 2);
        [b.to_vec(), a.to_vec()]
    };
    if all.len() < 2 {
        return Ok(());
    }
    let mut open: Vec<Vec<usize>> = split(&all).into();
    while let Some(set) = open.pop() {
        if tries.count >= MAX_TRIES {
            left.extend(set.iter().map(|&u| (u, None)));
            continue;
        }
        match (tries.go(tries.with(&set))?, &set[..]) {
            (Ok(()), _) => {}
            (Err(e), &[unit]) => left.push((unit, Some(e))),
            (Err(_), set) => open.extend(split(set)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fillet::fillet;
    use crate::geom::Frame;
    use crate::primitive::make_box;

    /// Units made, left and tries when those of `bad` cannot be made and the
    /// refusal names the bad one or not.
    fn run(n: usize, bad: &[usize], named: bool) -> (usize, Vec<usize>, usize) {
        let mut make = |set: &[usize]| match set.iter().find(|u| bad.contains(u)) {
            Some(u) => Err(*u),
            None => Ok(()),
        };
        let blame = |e: &usize, _: &[usize]| named.then_some(*e);
        let done = as_many(n, &mut make, &blame, &|_| false).unwrap();
        let left = done.left.iter().map(|l| l.0).collect();
        (done.taken.len(), left, done.tries)
    }

    #[test]
    fn the_bad_ones_are_left_out_and_named() {
        assert_eq!(run(10, &[], true), (10, vec![], 1));
        assert_eq!(run(10, &[6], true), (9, vec![6], 2));
        // By halves alone.
        assert_eq!(run(10, &[6], false), (9, vec![6], 7));
        assert_eq!(run(40, &[11], false), (39, vec![11], 11));
        // 21 by halves, then each of three once more with all the others; for 3
        // the halves made that very set already.
        assert_eq!(run(40, &[3, 4, 30], false), (37, vec![3, 4, 30], 23));
    }

    #[test]
    fn a_wrong_name_costs_tries_and_nothing_else() {
        let mut make = |set: &[usize]| if set.contains(&2) { Err(()) } else { Ok(()) };
        let blame = |_: &(), set: &[usize]| set.first().copied();
        let done = as_many(5, &mut make, &blame, &|_| false).unwrap();
        assert_eq!(done.taken, [0, 1, 3, 4]);
        assert_eq!(done.left.len(), 1);
    }

    #[test]
    fn of_two_that_exclude_each_other_the_first_stays() {
        let mut make = |set: &[usize]| match set.contains(&1) && set.contains(&3) {
            true => Err(()),
            false => Ok(()),
        };
        let done = as_many(4, &mut make, &|_, _| None, &|_| false).unwrap();
        assert_eq!((done.taken, done.left[0].0), (vec![0, 1, 2], 3));
    }

    #[test]
    fn none_at_all_gives_the_first_reason() {
        let mut make = |set: &[usize]| -> Result<(), usize> { Err(set.len()) };
        assert_eq!(
            as_many(3, &mut make, &|_, _| None, &|_| false).unwrap_err(),
            3
        );
        // A reason that stands for all ends it at once.
        let mut tries = 0;
        let mut make = |_: &[usize]| -> Result<(), ()> {
            tries += 1;
            Err(())
        };
        assert!(as_many(9, &mut make, &|_, _| None, &|_| true).is_err());
        assert_eq!(tries, 1);
    }

    /// Two parallel edges 20 apart do not take a radius of 12 together.
    #[test]
    fn of_two_edges_too_near_each_other_one_is_made() {
        let block = make_box(&Frame::WORLD, 40.0, 30.0, 20.0).unwrap();
        let sharp = sharp_edges(&block);
        assert_eq!(sharp.len(), 12);
        assert!(!sharp.iter().any(|&e| is_hollow(&block, e)));
        let chains = units(&block, &sharp, false);
        assert_eq!(chains.len(), 12);
        let along: Vec<EdgeId> = (sharp.iter().copied())
            .filter(|&e| {
                let edge = &block.edges[e];
                let (a, b) = (edge.eval(edge.t0), edge.eval(edge.t1));
                (a.x - b.x).abs() > 1.0 && a.y < 1.0
            })
            .collect();
        assert_eq!(along.len(), 2);
        let chains = units(&block, &along, false);
        let mut make = |set: &[usize]| {
            let edges: Vec<EdgeId> = set.iter().flat_map(|&u| chains[u].clone()).collect();
            fillet(&block, &edges, 12.0)
        };
        let blame = |e: &FilletError, set: &[usize]| blamed(&block, &chains, &e.into(), set);
        let done = as_many(2, &mut make, &blame, &|e| Fault::from(e) == Fault::All).unwrap();
        assert_eq!((done.taken.len(), done.left.len()), (1, 1));
    }
}
