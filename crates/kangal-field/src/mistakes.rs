// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a computed field is from its equations, element by element: where
//! a finer mesh helps. For fields that turn round currents and for flows
//! without sources, with the weights of R. Beck, R. Hiptmair, R. H. W. Hoppe,
//! B. Wohlmuth, ESAIM M2AN 34 (2000) 159, equations 10 to 18.
//!
//! With `curl H = J`, `H = X curl u`, and `div F = q`, `F = b u`:
//!
//! ```text
//! e² = h²/X ∫ |J - curl H|²  +  ½ Σ hF/X ∫ |[n × H]|²
//!    + h²/b ∫ |q - div F|²   +  ½ Σ hF/b ∫ |[n · F]|²
//! ```
//!
//! over an element with the longest edge `h` and its faces with `hF`; `[ ]` is
//! what jumps there. On an outer face the whole of what its condition still
//! lacks counts. The sum over all elements follows the square of the error up
//! to a factor nobody knows: it says where, not how much.
//!
//! The fields are taken as linear in an element, from its corners. There is no
//! physics here. Design: `docs/design/electro.md`, "A mesh that refines
//! itself".

use crate::vec3::{add, cross, dot, norm, sub, V3};
use crate::{TET_EDGES, TET_FACES};
use std::collections::HashMap;

/// The two parts of a vector that swings; of one that does not the second
/// one is 0.
pub type Pair = [V3; 2];

/// `H` at the corners of an element, and `X`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    pub field: [Pair; 4],
    /// Above 0.
    pub stiffness: f64,
}

/// `F` at the corners of an element, and `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flowing {
    pub flow: [Pair; 4],
    /// Above 0.
    pub strength: f64,
    /// What springs up in a unit of volume, in both parts.
    pub source: [f64; 2],
}

/// What is known of an element. With both parts the flow is the current the
/// field turns round, beside the given one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Local {
    pub turning: Option<Turning>,
    pub flowing: Option<Flowing>,
    /// A current that is the same in all of the element.
    pub given: Pair,
}

/// What is asked of the field at a face with an element on one side only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    /// Nothing: the unknown itself is given there, or the condition is not
    /// looked at.
    Held,
    /// `n × H` and `n · F` are 0.
    Free,
    /// `n × H`, `n` outwards, at the corners of the face.
    Turned([Pair; 3]),
}

/// A solution on tetrahedra with straight edges.
pub trait Solved {
    fn elements(&self) -> usize;
    fn nodes(&self, t: usize) -> [u32; 4];
    fn place(&self, node: u32) -> V3;
    /// `None`: nothing is computed in this element.
    fn local(&self, t: usize) -> Option<Local>;
    /// At a face of element `t`, anticlockwise seen from outside of it;
    /// `beside`: the element behind it, in which nothing is computed.
    fn edge(&self, t: usize, face: [u32; 3], beside: Option<usize>) -> Edge;
    /// Do both sides of an inner face have to agree? Not where a charge or a
    /// current sits on it. `face`: by rising numbers.
    fn agrees(&self, _face: [u32; 3]) -> bool {
        true
    }
}

fn rising(mut f: [u32; 3]) -> [u32; 3] {
    f.sort_unstable();
    f
}

/// `∫ |v|²` over a triangle or tetrahedron of size 1 of a `v` that is linear
/// between its corners.
fn mean_square<const N: usize>(v: &[Pair; N]) -> f64 {
    let (mut own, mut sum) = (0.0, Pair::default());
    for v in v {
        for (s, p) in sum.iter_mut().zip(v) {
            own += dot(*p, *p);
            add(s, 1.0, *p);
        }
    }
    let n = N as f64;
    (own + dot(sum[0], sum[0]) + dot(sum[1], sum[1])) / (n * (n + 1.0))
}

fn apart(a: Pair, b: Pair) -> Pair {
    [sub(a[0], b[0]), sub(a[1], b[1])]
}

fn around(n: V3, v: Pair) -> Pair {
    v.map(|v| cross(n, v))
}

/// The part of `v` along `n`, as a vector.
fn out(n: V3, v: Pair) -> Pair {
    v.map(|v| n.map(|x| x * dot(n, v)))
}

struct Shape {
    volume: f64,
    longest: f64,
    gradient: [V3; 4],
}

impl Shape {
    fn of(p: [V3; 4]) -> Shape {
        let [a, b, c] = [1, 2, 3].map(|i| sub(p[i], p[0]));
        let det = dot(a, cross(b, c));
        let over = |v: V3| v.map(|v| v / det);
        let [ga, gb, gc] = [over(cross(b, c)), over(cross(c, a)), over(cross(a, b))];
        let first = [0, 1, 2].map(|k| -(ga[k] + gb[k] + gc[k]));
        let edges = TET_EDGES.iter().map(|(i, j)| norm(sub(p[*i], p[*j])));
        Shape {
            volume: det.abs() / 6.0,
            longest: edges.fold(0.0, f64::max),
            gradient: [first, ga, gb, gc],
        }
    }
}

/// What the equations lack inside of an element.
fn inside(own: &Local, shape: &Shape) -> f64 {
    let mut sum = 0.0;
    let size = shape.longest * shape.longest * shape.volume;
    if let Some(turning) = &own.turning {
        let mut curl = Pair::default();
        for (g, h) in shape.gradient.iter().zip(&turning.field) {
            for (c, h) in curl.iter_mut().zip(h) {
                add(c, 1.0, cross(*g, *h));
            }
        }
        let rest = apart(curl, own.given);
        let flow = own.flowing.map_or([Pair::default(); 4], |f| f.flow);
        let lacks = flow.map(|f| apart(rest, f));
        sum += size / turning.stiffness * mean_square(&lacks);
    }
    if let Some(flowing) = &own.flowing {
        let mut springs = flowing.source.map(|q| -q);
        for (g, f) in shape.gradient.iter().zip(&flowing.flow) {
            for (s, f) in springs.iter_mut().zip(f) {
                *s += dot(*g, *f);
            }
        }
        let square = springs[0] * springs[0] + springs[1] * springs[1];
        sum += size / flowing.strength * square;
    }
    sum
}

/// A face seen from one of its elements.
struct Side {
    t: usize,
    own: Local,
    /// Where the corners of the face are in the element.
    at: [usize; 3],
}

impl Side {
    fn of(solved: &dyn Solved, t: usize, face: [u32; 3]) -> Option<Side> {
        let nodes = solved.nodes(t);
        let at = |v: u32| nodes.iter().position(|n| *n == v);
        Some(Side {
            t,
            own: solved.local(t)?,
            at: [at(face[0])?, at(face[1])?, at(face[2])?],
        })
    }

    fn turning(&self) -> Option<([Pair; 3], f64)> {
        let own = self.own.turning.as_ref()?;
        Some((self.at.map(|i| own.field[i]), own.stiffness))
    }

    fn flowing(&self) -> Option<([Pair; 3], f64)> {
        let own = self.own.flowing.as_ref()?;
        Some((self.at.map(|i| own.flow[i]), own.strength))
    }
}

struct Face {
    normal: V3,
    /// Area times longest edge.
    size: f64,
}

impl Face {
    fn of(p: [V3; 3]) -> Option<Face> {
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let twice = norm(n);
        let edges = [(0, 1), (1, 2), (2, 0)].map(|(i, j): (usize, usize)| norm(sub(p[i], p[j])));
        (twice > 0.0).then(|| Face {
            normal: n.map(|v| v / twice),
            size: 0.5 * twice * edges.into_iter().fold(0.0, f64::max),
        })
    }

    /// What of both sides does not fit, for each of them.
    fn between(&self, a: &Side, b: &Side) -> [f64; 2] {
        let n = self.normal;
        let differ = |a: [Pair; 3], b: [Pair; 3]| [0, 1, 2].map(|i| apart(a[i], b[i]));
        let mut sum = [0.0; 2];
        if let (Some((ha, xa)), Some((hb, xb))) = (a.turning(), b.turning()) {
            let jump = differ(ha, hb).map(|v| around(n, v));
            let both = 0.5 * self.size / (0.5 * (xa + xb)) * mean_square(&jump);
            sum = sum.map(|s| s + both);
        }
        match (a.flowing(), b.flowing()) {
            (Some((fa, ba)), Some((fb, bb))) => {
                let jump = differ(fa, fb).map(|v| out(n, v));
                let both = 0.5 * self.size / (0.5 * (ba + bb)) * mean_square(&jump);
                sum = sum.map(|s| s + both);
            }
            // A flow that ends here may not go through the face.
            (Some(own), None) => sum[0] += self.ending(own),
            (None, Some(own)) => sum[1] += self.ending(own),
            (None, None) => {}
        }
        sum
    }

    fn ending(&self, (flow, strength): ([Pair; 3], f64)) -> f64 {
        let through = flow.map(|v| out(self.normal, v));
        self.size / strength * mean_square(&through)
    }

    fn at_edge(&self, own: &Side, edge: Edge) -> f64 {
        let wanted = match edge {
            Edge::Held => return 0.0,
            Edge::Free => [Pair::default(); 3],
            Edge::Turned(wanted) => wanted,
        };
        let mut sum = 0.0;
        if let Some((h, x)) = own.turning() {
            let lacks = [0, 1, 2].map(|i| apart(around(self.normal, h[i]), wanted[i]));
            sum += self.size / x * mean_square(&lacks);
        }
        if let (Some(flow), Edge::Free) = (own.flowing(), edge) {
            sum += self.ending(flow);
        }
        sum
    }
}

/// `e²` of each element; 0 where nothing is computed.
pub fn mistakes(solved: &dyn Solved) -> Vec<f64> {
    let count = solved.elements();
    let mut sums = vec![0.0; count];
    // Of each face the element that came first, until the other one comes.
    let mut waiting: HashMap<[u32; 3], usize> = HashMap::new();
    let mut pairs = Vec::with_capacity(2 * count);
    for t in 0..count {
        let nodes = solved.nodes(t);
        for f in TET_FACES {
            let key = rising(f.map(|i| nodes[i]));
            match waiting.remove(&key) {
                Some(first) => pairs.push((first, Some(t), key)),
                None => {
                    waiting.insert(key, t);
                }
            }
        }
        if let Some(own) = solved.local(t) {
            let shape = Shape::of(nodes.map(|v| solved.place(v)));
            sums[t] += inside(&own, &shape);
        }
    }
    let first = pairs.len();
    pairs.extend(waiting.into_iter().map(|(key, t)| (t, None, key)));
    // A map has no order, and a sum follows the order.
    pairs[first..].sort_unstable_by_key(|p| p.2);
    for (first, second, key) in pairs {
        let of = |t: usize| Side::of(solved, t, key);
        let (a, b) = (of(first), second.and_then(of));
        let (own, beside) = match (&a, &b) {
            (Some(a), Some(b)) => {
                if solved.agrees(key) {
                    if let Some(face) = Face::of(key.map(|v| solved.place(v))) {
                        let [first, second] = face.between(a, b);
                        sums[a.t] += first;
                        sums[b.t] += second;
                    }
                }
                continue;
            }
            (Some(a), None) => (a, second),
            (None, Some(b)) => (b, Some(first)),
            (None, None) => continue,
        };
        let nodes = solved.nodes(own.t);
        let seen = TET_FACES.map(|f| f.map(|i| nodes[i]));
        let Some(seen) = seen.into_iter().find(|f| rising(*f) == key) else {
            continue;
        };
        let Some(face) = Face::of(seen.map(|v| solved.place(v))) else {
            continue;
        };
        // In the order the corners are seen from outside.
        if let Some(own) = Side::of(solved, own.t, seen) {
            sums[own.t] += face.at_edge(&own, solved.edge(own.t, seen, beside));
        }
    }
    sums
}

#[cfg(test)]
#[path = "mistakes_tests.rs"]
mod tests;
