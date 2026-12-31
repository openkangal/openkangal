// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the bars of a frame end (docs/design/frame.md, "Corners"): planes from the
//! drawn lines and the sections alone, never from a bar that is cut already, so
//! that the order in which they are made changes nothing.

use super::lines::{named, Bar, Layout};
use super::{CornerKind, Frame, PlateKind};
use crate::body::Failure;
use glam::DVec3;

/// Above this angle between two bars they go on straight.
const STRAIGHT: f64 = 175.0;
/// Below it a mitre is a needle.
const SHARP: f64 = 15.0;
/// Two depths are the same within this, mm.
const SAME: f64 = 1e-3;
/// The sine under which a bar cannot end on another: they run along each other.
const ALONG: f64 = 0.087;
/// A bar ends flat on a side that is flat over this part of its width; what is left
/// is the round of the corner.
const WIDE: f64 = 0.5;

/// What cuts one end of a bar.
#[derive(Clone, Debug, Default)]
pub(super) struct End {
    /// Point and normal of each plane; what the normal points to stays.
    pub planes: Vec<[DVec3; 2]>,
    /// The bars whose full outline is taken off.
    pub copes: Vec<usize>,
    /// The bar is made longer by this before it is cut.
    pub past: f64,
}

impl End {
    fn cut(&mut self, at: DVec3, normal: DVec3) {
        let normal = normal.normalize();
        let same =
            |p: &[DVec3; 2]| p[1].dot(normal) > 1.0 - 1e-12 && (p[0] - at).dot(normal).abs() < 1e-9;
        if !self.planes.iter().any(same) {
            self.planes.push([at, normal]);
        }
    }
}

fn degrees(a: DVec3, b: DVec3) -> f64 {
    a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The part of `d` square to the unit `t`.
fn square(d: DVec3, t: DVec3) -> Option<DVec3> {
    let s = d - t * d.dot(t);
    (s.length() > ALONG).then(|| s.normalize())
}

/// From the node to the corner between the inner sides of two bars that go away
/// along `t1` and `t2`.
pub(super) fn inner(a: &Bar, t1: DVec3, b: &Bar, t2: DVec3) -> Option<DVec3> {
    let (w1, w2) = (square(t2, t1)?, square(t1, t2)?);
    let (p, q) = (a.reach(w1), b.reach(w2));
    let along = (q + p * t1.dot(t2)) / t1.cross(t2).length();
    Some(t1 * along + w1 * p)
}

struct Node<'a> {
    at: DVec3,
    bars: &'a [Bar],
    gap: f64,
    flat: bool,
}

/// Two bars, each cut through the corner of their inner and that of their outer
/// sides. None when their depths differ: a flat cut would leave a step.
fn mitre_two(n: &Node, [one, two]: [(usize, usize); 2]) -> Option<[End; 2]> {
    let [a, b] = [&n.bars[one.0], &n.bars[two.0]];
    let (t1, t2) = (a.away(one.1), b.away(two.1));
    let m = t1.cross(t2).normalize();
    for side in [m, -m] {
        if (a.reach(side) - b.reach(side)).abs() > SAME {
            return None;
        }
    }
    // Square to each bar, towards the other one.
    let (w1, w2) = (square(t2, t1)?, square(t1, t2)?);
    // The point that is `p` off the first line and `q` off the second one.
    let sin = t1.cross(t2).length();
    let cos = t1.dot(t2);
    let meet = |p: f64, q: f64| {
        // On w1: x = s t1 + p w1, and x . w2 = q.
        let s = (q + p * cos) / sin;
        t1 * s + w1 * p
    };
    let inner = meet(a.reach(w1), b.reach(w2));
    let outer = meet(-a.reach(-w1), -b.reach(-w2));
    let normal = (inner - outer).cross(m).normalize();
    let normal = if normal.dot(t1) < 0.0 {
        -normal
    } else {
        normal
    };
    let far = inner.length().max(outer.length());
    let past = far + a.cut.radius().max(b.cut.radius()) + n.gap;
    let end = |normal: DVec3| {
        let mut end = End {
            past,
            ..End::default()
        };
        end.cut(n.at + outer + normal * (0.5 * n.gap), normal);
        end
    };
    Some([end(normal), end(-normal)])
}

/// Every bar keeps the points it is nearest to by direction.
fn mitre_all(n: &Node, here: &[(usize, usize)]) -> Vec<End> {
    let ways: Vec<DVec3> = here.iter().map(|(b, e)| n.bars[*b].away(*e)).collect();
    let widest = here.iter().map(|(b, _)| n.bars[*b].cut.radius());
    let widest = widest.fold(0.0, f64::max);
    let one = |i: usize| {
        let mut end = End::default();
        for (_, other) in ways.iter().enumerate().filter(|(j, _)| *j != i) {
            let normal = (ways[i] - *other).normalize();
            let half = (0.5 * degrees(ways[i], *other)).to_radians();
            end.past = end.past.max(widest / half.tan() + widest + n.gap);
            end.cut(n.at + normal * (0.5 * n.gap), normal);
        }
        end
    };
    (0..here.len()).map(one).collect()
}

/// The first of `here` runs to the far side of the others, unless a bar passes; each
/// other one ends on the near side of those before it.
fn in_turn(n: &Node, here: &[(usize, usize)], passing: &[usize]) -> Result<Vec<End>, Failure> {
    let mut out: Vec<End> = Vec::with_capacity(here.len());
    for (k, &(b, e)) in here.iter().enumerate() {
        let bar = &n.bars[b];
        let t = bar.away(e);
        let mut end = End::default();
        if k == 0 && passing.is_empty() {
            // Of several far sides the furthest.
            let mut most: Option<(f64, DVec3, f64)> = None;
            for &(o, _) in &here[1..] {
                let other = &n.bars[o];
                let Some(normal) = square(-t, other.along()) else {
                    // One goes on straight: they meet at the node.
                    most = None;
                    break;
                };
                let high = other.reach(normal);
                let way = high / normal.dot(-t);
                if most.is_none_or(|m| way > m.0) {
                    most = Some((way, normal, high));
                }
            }
            match most {
                Some((way, normal, high)) => {
                    let lean = normal.dot(-t);
                    end.past = way.max(0.0) + 2.0 * bar.cut.radius() / lean + 1.0;
                    end.cut(n.at + normal * high, -normal);
                }
                // Only bars that go on straight.
                None => {
                    end.past = 1.0;
                    end.cut(n.at + t * (0.5 * n.gap), t);
                }
            }
            out.push(end);
            continue;
        }
        let before = passing.iter().chain(here[..k].iter().map(|h| &h.0));
        for &o in before {
            let other = &n.bars[o];
            let along = other.along();
            let Some(normal) = square(t, along) else {
                let ends_here = here.iter().find(|h| h.0 == o);
                let against = ends_here.is_some_and(|h| other.away(h.1).dot(t) < 0.0);
                if !against {
                    return Err(Failure {
                        key: "err_frame_along",
                        detail: named(&[bar, other]),
                    });
                }
                end.past = end.past.max(1.0);
                end.cut(n.at + t * (0.5 * n.gap), t);
                continue;
            };
            let across = along.cross(normal);
            let flat = other.cut.flat(other.flat(normal));
            let own = [-bar.reach(-across), bar.reach(across)];
            let wide = flat.is_some_and(|f| {
                // Its places are counted along the turned normal.
                let side = other.flat(normal).perp();
                let way = other.u * side.x + other.v * side.y;
                let f = if way.dot(across) < 0.0 {
                    [-f[1], -f[0]]
                } else {
                    f
                };
                let common = f[1].min(own[1]) - f[0].max(own[0]);
                common >= WIDE * (own[1] - own[0])
            });
            let radius = bar.cut.radius();
            if n.flat || wide {
                let high = other.reach(normal) + n.gap;
                end.past = end
                    .past
                    .max(2.0 * radius / normal.dot(t) + (-high).max(0.0) + 1.0);
                end.cut(n.at + normal * high, normal);
            } else {
                end.copes.push(o);
            }
        }
        out.push(end);
    }
    Ok(out)
}

/// How the bars at `node` go one after the other: those passing it first, then as
/// the corner says, then as the lines were picked.
pub(super) fn order(data: &Frame, layout: &Layout, node: usize) -> Vec<(usize, usize)> {
    let mut here = layout.ending(node);
    let rule = rule_at(data, layout, node);
    if let Some(rule) = rule {
        let place = |b: usize| {
            let own = rule.order.iter().position(|k| layout.bars[b].is(k));
            own.unwrap_or(rule.order.len())
        };
        here.sort_by_key(|h| place(h.0));
    }
    here
}

/// What was set for this corner alone.
pub(super) fn rule_at<'a>(
    data: &'a Frame,
    layout: &Layout,
    node: usize,
) -> Option<&'a super::Corner> {
    data.corners.iter().find(|c| {
        let bar = layout.find(&c.bar).map(|b| &layout.bars[b]);
        bar.is_some_and(|b| b.nodes[usize::from(c.end)] == node)
    })
}

/// The cuts of both ends of every bar, and whether a mitre was made in turn because
/// the sections do not fit.
pub(super) fn ends(data: &Frame, layout: &Layout) -> Result<(Vec<[End; 2]>, bool), Failure> {
    let mut out = vec![[End::default(), End::default()]; layout.bars.len()];
    let mut stepped = false;
    if !(data.gap.is_finite() && data.gap >= 0.0) {
        return Err("err_frame_gap".into());
    }
    for node in 0..layout.nodes.len() {
        let here = order(data, layout, node);
        let passing = &layout.passing[node];
        let n = Node {
            at: layout.nodes[node],
            bars: &layout.bars,
            gap: data.gap,
            flat: data.flat,
        };
        let cuts = match (&here[..], passing.is_empty()) {
            ([], _) => continue,
            ([one], true) => vec![free(data, layout, *one)],
            _ => {
                let usual = if here.len() == 2 { data.two } else { data.more };
                let kind = rule_at(data, layout, node).map_or(usual, |c| c.kind);
                let way = |h: &(usize, usize)| layout.bars[h.0].away(h.1);
                let pairs = here.iter().enumerate();
                let sharp = pairs
                    .flat_map(|(i, a)| here[i + 1..].iter().map(move |b| (a, b)))
                    .find(|(a, b)| degrees(way(a), way(b)) < SHARP);
                match kind {
                    CornerKind::Mitre if passing.is_empty() => {
                        if let Some((a, b)) = sharp {
                            return Err(Failure {
                                key: "err_frame_sharp",
                                detail: named(&[&layout.bars[a.0], &layout.bars[b.0]]),
                            });
                        }
                        match here[..] {
                            [a, b] if degrees(way(&a), way(&b)) <= STRAIGHT => {
                                match mitre_two(&n, [a, b]) {
                                    Some(cuts) => cuts.to_vec(),
                                    None => {
                                        stepped = true;
                                        in_turn(&n, &here, passing)?
                                    }
                                }
                            }
                            [_, _] => in_turn(&n, &here, passing)?,
                            _ => mitre_all(&n, &here),
                        }
                    }
                    _ => in_turn(&n, &here, passing)?,
                }
            }
        };
        for ((b, e), cut) in here.into_iter().zip(cuts) {
            out[b][e] = cut;
        }
    }
    Ok((out, stepped))
}

/// A free end: square, and shorter by the plate that is set on it.
fn free(data: &Frame, layout: &Layout, (b, e): (usize, usize)) -> End {
    let bar = &layout.bars[b];
    let on = data.plates.iter().filter(|p| {
        matches!(p.kind, PlateKind::Cap | PlateKind::Foot { .. })
            && bar.is(&p.bar)
            && layout.find(&p.bar) == Some(b)
            && usize::from(p.end) == e
    });
    let thick: f64 = on.map(|p| p.thickness.max(0.0)).sum();
    End {
        past: -thick,
        ..End::default()
    }
}
