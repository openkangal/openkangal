// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat 2D drawing primitives (docs/design/drafting.md).
//!
//! This is the one vocabulary the drafting layers share: hidden-line views
//! ([`crate::hlr`]) produce it, the drawing document places it on a sheet,
//! the app's sheet canvas paints it, and the PDF / DXF writers emit it.
//! Coordinates are millimetres in the plane of whatever holds them (a view's
//! own plane before placement, the sheet after).

use glam::DVec2;
use std::f64::consts::TAU;

/// How a stroke is drawn (ISO 128 line types).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LineType {
    /// Visible edges, frames, text.
    #[default]
    Continuous,
    /// Hidden edges.
    Dashed,
    /// Axis and centre lines.
    Chain,
    /// Adjacent parts, extreme positions.
    Phantom,
    /// A continuous line on a sheet to be cut that the cutter does not go
    /// along: engraved, or a sign.
    Mark,
}

/// The pen a primitive is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub line: LineType,
    /// Line width in millimetres on paper.
    pub width: f64,
    /// sRGB, 0-255.
    pub color: [u8; 3],
}

impl Default for Pen {
    fn default() -> Self {
        Pen {
            line: LineType::Continuous,
            width: 0.35,
            color: [0, 0, 0],
        }
    }
}

/// Text anchoring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Anchor {
    #[default]
    BottomLeft,
    BottomCenter,
    Center,
    TopLeft,
}

/// One drawable thing.
#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Line {
        a: DVec2,
        b: DVec2,
    },
    /// Counter-clockwise from `start` to `end` (radians, measured from +x).
    Arc {
        center: DVec2,
        radius: f64,
        start: f64,
        end: f64,
    },
    Circle {
        center: DVec2,
        radius: f64,
    },
    /// An open or closed chain of points (free-form curves come as these).
    Polyline {
        points: Vec<DVec2>,
        closed: bool,
    },
    Text {
        at: DVec2,
        height: f64,
        angle: f64,
        anchor: Anchor,
        text: String,
    },
    /// A filled or hatched area: outer loop first, then holes. `pattern`
    /// is the hatch angle and spacing in millimetres, `None` for a solid fill.
    Area {
        loops: Vec<Vec<DVec2>>,
        pattern: Option<(f64, f64)>,
    },
}

/// A primitive with its pen.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub prim: Prim,
    pub pen: Pen,
}

/// A whole sheet ready to paint or export: its paper size in millimetres
/// (width, height, landscape as given) and everything on it, in sheet
/// coordinates with the origin at the lower left corner of the paper.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sheet {
    pub size: DVec2,
    pub strokes: Vec<Stroke>,
}

impl Prim {
    /// The primitive turned about the origin, counter-clockwise.
    pub fn turned(&self, angle: f64) -> Prim {
        let way = DVec2::from_angle(angle);
        let p = |v: &DVec2| way.rotate(*v);
        match self {
            Prim::Line { a, b } => Prim::Line { a: p(a), b: p(b) },
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => Prim::Arc {
                center: p(center),
                radius: *radius,
                start: start + angle,
                end: end + angle,
            },
            Prim::Circle { center, radius } => Prim::Circle {
                center: p(center),
                radius: *radius,
            },
            Prim::Polyline { points, closed } => Prim::Polyline {
                points: points.iter().map(p).collect(),
                closed: *closed,
            },
            Prim::Text {
                at,
                height,
                angle: own,
                anchor,
                text,
            } => Prim::Text {
                at: p(at),
                height: *height,
                angle: own + angle,
                anchor: *anchor,
                text: text.clone(),
            },
            Prim::Area { loops, pattern } => Prim::Area {
                loops: loops.iter().map(|l| l.iter().map(p).collect()).collect(),
                pattern: pattern.map(|(own, wide)| (own + angle, wide)),
            },
        }
    }

    /// The primitive moved by `t` after scaling by `s` about the origin.
    pub fn placed(&self, s: f64, t: DVec2) -> Prim {
        let p = |v: DVec2| v * s + t;
        match self {
            Prim::Line { a, b } => Prim::Line { a: p(*a), b: p(*b) },
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => Prim::Arc {
                center: p(*center),
                radius: radius * s,
                start: *start,
                end: *end,
            },
            Prim::Circle { center, radius } => Prim::Circle {
                center: p(*center),
                radius: radius * s,
            },
            Prim::Polyline { points, closed } => Prim::Polyline {
                points: points.iter().map(|v| p(*v)).collect(),
                closed: *closed,
            },
            Prim::Text {
                at,
                height,
                angle,
                anchor,
                text,
            } => Prim::Text {
                at: p(*at),
                height: height * s,
                angle: *angle,
                anchor: *anchor,
                text: text.clone(),
            },
            Prim::Area { loops, pattern } => Prim::Area {
                loops: loops
                    .iter()
                    .map(|l| l.iter().map(|v| p(*v)).collect())
                    .collect(),
                pattern: *pattern,
            },
        }
    }
}

/// A region strokes are cut to: the circle of a detail view, the profile
/// of a breakout (any simple polygon, closed implicitly).
#[derive(Clone, Debug, PartialEq)]
pub enum ClipRegion {
    Circle { center: DVec2, radius: f64 },
    Polygon(Vec<DVec2>),
}

impl ClipRegion {
    /// Whether `p` is strictly inside (polygons by the even-odd rule).
    pub fn contains(&self, p: DVec2) -> bool {
        match self {
            ClipRegion::Circle { center, radius } => p.distance(*center) < *radius,
            ClipRegion::Polygon(poly) => even_odd(std::slice::from_ref(poly), p),
        }
    }

    /// Fractions in `(0, 1)` where the segment `ab` crosses the boundary.
    fn on_segment(&self, a: DVec2, b: DVec2) -> Vec<f64> {
        let mut out = Vec::new();
        match self {
            ClipRegion::Circle { center, radius } => {
                let d = b - a;
                let f = a - *center;
                let (qa, qb, qc) = (
                    d.length_squared(),
                    2.0 * f.dot(d),
                    f.length_squared() - radius * radius,
                );
                let disc = qb * qb - 4.0 * qa * qc;
                if qa > 0.0 && disc > 0.0 {
                    let r = disc.sqrt();
                    out.extend([(-qb - r) / (2.0 * qa), (-qb + r) / (2.0 * qa)]);
                }
            }
            ClipRegion::Polygon(poly) => {
                for k in 0..poly.len() {
                    let (c, d) = (poly[k], poly[(k + 1) % poly.len()]);
                    if let Some((f, _)) = seg_seg(a, b, c, d) {
                        out.push(f);
                    }
                }
            }
        }
        out.retain(|f| *f > 1e-12 && *f < 1.0 - 1e-12);
        out.sort_by(f64::total_cmp);
        out
    }

    /// Angles (radians from +x, in `[0, 2π)`) where the circle about `c`
    /// of radius `r` crosses the boundary.
    fn on_circle(&self, c: DVec2, r: f64) -> Vec<f64> {
        let ang = |p: DVec2| (p - c).y.atan2((p - c).x).rem_euclid(TAU);
        let mut out = Vec::new();
        match self {
            ClipRegion::Circle { center, radius } => {
                let d = center.distance(c);
                if d > 1e-12 && d < r + radius && d > (r - radius).abs() {
                    let x = (d * d + r * r - radius * radius) / (2.0 * d);
                    let h = (r * r - x * x).max(0.0).sqrt();
                    let u = (*center - c) / d;
                    let m = c + u * x;
                    out.extend([ang(m + u.perp() * h), ang(m - u.perp() * h)]);
                }
            }
            ClipRegion::Polygon(poly) => {
                for k in 0..poly.len() {
                    let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                    let d = b - a;
                    let f = a - c;
                    let (qa, qb, qc) = (
                        d.length_squared(),
                        2.0 * f.dot(d),
                        f.length_squared() - r * r,
                    );
                    let disc = qb * qb - 4.0 * qa * qc;
                    if qa > 0.0 && disc > 0.0 {
                        let s = disc.sqrt();
                        for t in [(-qb - s) / (2.0 * qa), (-qb + s) / (2.0 * qa)] {
                            if (0.0..1.0).contains(&t) {
                                out.push(ang(a + d * t));
                            }
                        }
                    }
                }
            }
        }
        out.sort_by(f64::total_cmp);
        out
    }

    /// The boundary as a counter-clockwise polygon (circles at 0.01 mm
    /// chord, 256 to 2048 sides).
    fn polygon(&self) -> Vec<DVec2> {
        match self {
            ClipRegion::Circle { center, radius } => {
                let step = 2.0 * (1.0 - (0.01 / radius).min(1.0)).acos();
                let n = (TAU / step.max(1e-9)).ceil().clamp(256.0, 2048.0) as usize;
                (0..n)
                    .map(|k| {
                        let a = TAU * (k as f64 + 0.5) / n as f64;
                        *center + DVec2::new(a.cos(), a.sin()) * *radius
                    })
                    .collect()
            }
            ClipRegion::Polygon(poly) => {
                let mut p = poly.clone();
                if signed_area(&p) < 0.0 {
                    p.reverse();
                }
                p
            }
        }
    }
}

/// Where segments `ab` and `cd` cross: the fractions along each.
fn seg_seg(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Option<(f64, f64)> {
    let (r, s) = (b - a, d - c);
    let den = r.perp_dot(s);
    if den.abs() <= 1e-15 * r.length() * s.length() {
        return None;
    }
    let f = (c - a).perp_dot(s) / den;
    let g = (c - a).perp_dot(r) / den;
    ((0.0..=1.0).contains(&f) && (0.0..=1.0).contains(&g)).then_some((f, g))
}

/// Even-odd containment in a set of loops.
fn even_odd(loops: &[Vec<DVec2>], p: DVec2) -> bool {
    let mut inside = false;
    for lp in loops {
        let n = lp.len();
        for i in 0..n {
            let (a, b) = (lp[i], lp[(i + 1) % n]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
        }
    }
    inside
}

/// Signed area of a loop (counter-clockwise positive).
pub fn signed_area(lp: &[DVec2]) -> f64 {
    let n = lp.len();
    (0..n).map(|i| lp[i].perp_dot(lp[(i + 1) % n])).sum::<f64>() / 2.0
}

impl Prim {
    /// The parts of the primitive inside the region (`inside`), or outside
    /// it, for detail and breakout views. Lines, arcs and circles are cut
    /// exactly and stay what they are; polylines are cut segment by
    /// segment; texts are kept or dropped by their anchor point; areas are
    /// cut as regions (even-odd), their loops largest first.
    pub fn clipped(&self, region: &ClipRegion, inside: bool) -> Vec<Prim> {
        let keep = |p: DVec2| region.contains(p) == inside;
        match self {
            Prim::Line { a, b } => {
                let mut fs = vec![0.0];
                fs.extend(region.on_segment(*a, *b));
                fs.push(1.0);
                fs.windows(2)
                    .filter(|w| keep(a.lerp(*b, 0.5 * (w[0] + w[1]))))
                    .map(|w| Prim::Line {
                        a: a.lerp(*b, w[0]),
                        b: a.lerp(*b, w[1]),
                    })
                    .collect()
            }
            Prim::Circle { center, radius } => {
                let cuts = region.on_circle(*center, *radius);
                if cuts.is_empty() {
                    let p = *center + DVec2::X * *radius;
                    return if keep(p) {
                        vec![self.clone()]
                    } else {
                        Vec::new()
                    };
                }
                arcs(*center, *radius, &cuts, cuts[0], cuts[0] + TAU, &keep)
            }
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let mut span = (end - start).rem_euclid(TAU);
                if span < 1e-12 {
                    span = TAU;
                }
                let mut cuts: Vec<f64> = region
                    .on_circle(*center, *radius)
                    .into_iter()
                    .map(|a| start + (a - start).rem_euclid(TAU))
                    .filter(|a| *a > *start && *a < start + span)
                    .collect();
                cuts.sort_by(f64::total_cmp);
                arcs(*center, *radius, &cuts, *start, start + span, &keep)
            }
            Prim::Polyline { points, closed } => {
                let mut segs: Vec<(DVec2, DVec2)> =
                    points.windows(2).map(|w| (w[0], w[1])).collect();
                if *closed && points.len() > 2 {
                    segs.push((points[points.len() - 1], points[0]));
                }
                let mut runs: Vec<Vec<DVec2>> = Vec::new();
                let mut open = false;
                let mut cut = false;
                let mut dropped = false;
                for (a, b) in segs {
                    let mut fs = vec![0.0];
                    fs.extend(region.on_segment(a, b));
                    fs.push(1.0);
                    cut |= fs.len() > 2;
                    for w in fs.windows(2) {
                        let (p, q) = (a.lerp(b, w[0]), a.lerp(b, w[1]));
                        if keep(a.lerp(b, 0.5 * (w[0] + w[1]))) {
                            if !open {
                                runs.push(vec![p]);
                                open = true;
                            }
                            runs.last_mut().unwrap().push(q);
                        } else {
                            open = false;
                            dropped = true;
                        }
                    }
                }
                if !cut && !dropped {
                    return vec![self.clone()];
                }
                // A closed chain cut open: its last run goes on into the
                // first.
                if *closed && runs.len() > 1 && open && runs[0][0] == points[0] {
                    let first = runs.remove(0);
                    runs.last_mut().unwrap().extend(first.into_iter().skip(1));
                }
                runs.into_iter()
                    .filter(|r| r.len() >= 2)
                    .map(|points| Prim::Polyline {
                        points,
                        closed: false,
                    })
                    .collect()
            }
            Prim::Text { at, .. } => {
                if keep(*at) {
                    vec![self.clone()]
                } else {
                    Vec::new()
                }
            }
            Prim::Area { loops, pattern } => {
                let loops = clip_area(loops, &region.polygon(), inside);
                if loops.is_empty() {
                    Vec::new()
                } else {
                    vec![Prim::Area {
                        loops,
                        pattern: *pattern,
                    }]
                }
            }
        }
    }
}

/// The arcs between consecutive cut angles over `[from, to]` that are
/// kept, neighbours joined.
fn arcs(
    center: DVec2,
    radius: f64,
    cuts: &[f64],
    from: f64,
    to: f64,
    keep: &dyn Fn(DVec2) -> bool,
) -> Vec<Prim> {
    let mut ts = vec![from];
    ts.extend(cuts.iter().copied().filter(|a| *a > from && *a < to));
    ts.push(to);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for w in ts.windows(2) {
        let m = 0.5 * (w[0] + w[1]);
        if w[1] - w[0] > 1e-12 && keep(center + DVec2::new(m.cos(), m.sin()) * radius) {
            match out.last_mut() {
                Some(last) if (last.1 - w[0]).abs() < 1e-12 => last.1 = w[1],
                _ => out.push((w[0], w[1])),
            }
        }
    }
    out.into_iter()
        .map(|(a, b)| Prim::Arc {
            center,
            radius,
            start: a.rem_euclid(TAU),
            end: b.rem_euclid(TAU),
        })
        .collect()
}

/// The region of `loops` (even-odd) inside (or outside) the polygon `clip`,
/// as loops, largest first: the loops' edges on the kept side and the
/// clip's edges within the region, chained by their shared ends.
fn clip_area(loops: &[Vec<DVec2>], clip: &[DVec2], inside: bool) -> Vec<Vec<DVec2>> {
    fn edges(lps: &[Vec<DVec2>]) -> Vec<(DVec2, DVec2)> {
        lps.iter()
            .filter(|l| l.len() >= 2)
            .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
            .filter(|(a, b)| a != b)
            .collect()
    }
    let clip_loop = vec![clip.to_vec()];
    let ours = edges(loops);
    let theirs = edges(&clip_loop);
    // Split points shared by both sides, so the chains meet exactly.
    let mut cut_ours: Vec<Vec<(f64, DVec2)>> = vec![Vec::new(); ours.len()];
    let mut cut_theirs: Vec<Vec<(f64, DVec2)>> = vec![Vec::new(); theirs.len()];
    for (i, &(a, b)) in ours.iter().enumerate() {
        for (j, &(c, d)) in theirs.iter().enumerate() {
            if let Some((f, g)) = seg_seg(a, b, c, d) {
                // Crossings at an end are that end, exactly.
                let p = match (f, g) {
                    (f, _) if f < 1e-12 => a,
                    (f, _) if f > 1.0 - 1e-12 => b,
                    (_, g) if g < 1e-12 => c,
                    (_, g) if g > 1.0 - 1e-12 => d,
                    _ => a.lerp(b, f),
                };
                cut_ours[i].push((f, p));
                cut_theirs[j].push((g, p));
            }
        }
    }
    let mut kept: Vec<(DVec2, DVec2)> = Vec::new();
    let mut take =
        |segs: &[(DVec2, DVec2)], cuts: &mut [Vec<(f64, DVec2)>], test: &dyn Fn(DVec2) -> bool| {
            for (k, &(a, b)) in segs.iter().enumerate() {
                cuts[k].sort_by(|x, y| x.0.total_cmp(&y.0));
                let mut pts = vec![a];
                pts.extend(cuts[k].iter().map(|c| c.1));
                pts.push(b);
                for w in pts.windows(2) {
                    if w[0] != w[1] && test(w[0].lerp(w[1], 0.5)) {
                        kept.push((w[0], w[1]));
                    }
                }
            }
        };
    take(&ours, &mut cut_ours, &|p| even_odd(&clip_loop, p) == inside);
    take(&theirs, &mut cut_theirs, &|p| even_odd(loops, p));
    let key = |p: DVec2| (p.x.to_bits(), p.y.to_bits());
    let mut at: std::collections::HashMap<(u64, u64), Vec<usize>> =
        std::collections::HashMap::new();
    for (i, (a, b)) in kept.iter().enumerate() {
        at.entry(key(*a)).or_default().push(i);
        at.entry(key(*b)).or_default().push(i);
    }
    let mut used = vec![false; kept.len()];
    let mut out: Vec<Vec<DVec2>> = Vec::new();
    for s in 0..kept.len() {
        if used[s] {
            continue;
        }
        used[s] = true;
        let (start, mut cur) = kept[s];
        let mut lp = vec![start];
        while cur != start {
            lp.push(cur);
            let Some(&next) = at[&key(cur)].iter().find(|&&i| !used[i]) else {
                break;
            };
            used[next] = true;
            let (a, b) = kept[next];
            cur = if a == cur { b } else { a };
        }
        if lp.len() >= 3 {
            out.push(lp);
        }
    }
    out.sort_by(|a, b| signed_area(b).abs().total_cmp(&signed_area(a).abs()));
    out
}

/// Points of a primitive: its points, an arc's ends and middle, a circle's
/// quarter points, a text's anchor.
pub fn prim_points(p: &Prim) -> Vec<DVec2> {
    match p {
        Prim::Line { a, b } => vec![*a, *b],
        Prim::Polyline { points, .. } => points.clone(),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let span = (end - start).rem_euclid(TAU);
            [0.0, 0.5, 1.0]
                .iter()
                .map(|f| *center + DVec2::from_angle(start + span * f) * *radius)
                .collect()
        }
        Prim::Circle { center, radius } => (0..4)
            .map(|k| *center + DVec2::from_angle(TAU * k as f64 / 4.0) * *radius)
            .collect(),
        Prim::Text { at, .. } => vec![*at],
        Prim::Area { loops, .. } => loops.iter().flatten().copied().collect(),
    }
}

/// The strokes cut to the region (see [`Prim::clipped`]), pens kept.
pub fn clip_strokes(strokes: &[Stroke], region: &ClipRegion, inside: bool) -> Vec<Stroke> {
    strokes
        .iter()
        .flat_map(|s| {
            s.prim
                .clipped(region, inside)
                .into_iter()
                .map(move |prim| Stroke { prim, pen: s.pen })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_4, PI};

    #[test]
    fn a_line_through_a_circle_keeps_its_chord() {
        let region = ClipRegion::Circle {
            center: DVec2::ZERO,
            radius: 5.0,
        };
        let line = Prim::Line {
            a: DVec2::new(-10.0, 0.0),
            b: DVec2::new(10.0, 0.0),
        };
        let inside = line.clipped(&region, true);
        assert_eq!(inside.len(), 1);
        let Prim::Line { a, b } = inside[0] else {
            panic!("{inside:?}")
        };
        assert!((a.distance(b) - 10.0).abs() < 1e-9);
        assert_eq!(line.clipped(&region, false).len(), 2);
    }

    #[test]
    fn a_circle_cut_by_a_square_gives_four_arcs() {
        let square = ClipRegion::Polygon(vec![
            DVec2::new(-4.0, -4.0),
            DVec2::new(4.0, -4.0),
            DVec2::new(4.0, 4.0),
            DVec2::new(-4.0, 4.0),
        ]);
        let circle = Prim::Circle {
            center: DVec2::ZERO,
            radius: 5.0,
        };
        // Inside the square: the arcs about the diagonals; the arcs about
        // the axes stick out of it.
        let inside = circle.clipped(&square, true);
        assert_eq!(inside.len(), 4, "{inside:?}");
        let outside = circle.clipped(&square, false);
        assert_eq!(outside.len(), 4, "{outside:?}");
        let span = |p: &Prim| match p {
            Prim::Arc { start, end, .. } => (end - start).rem_euclid(TAU),
            _ => panic!("{p:?}"),
        };
        let total: f64 = inside.iter().chain(&outside).map(span).sum();
        assert!((total - TAU).abs() < 1e-9, "{total}");
        let corner = 2.0 * (FRAC_PI_4 - (0.8f64).acos()).abs();
        for p in &inside {
            assert!((span(p) - corner).abs() < 1e-9, "{p:?}");
        }
    }

    #[test]
    fn an_area_cut_by_a_detail_circle() {
        let area = Prim::Area {
            loops: vec![vec![
                DVec2::new(0.0, -10.0),
                DVec2::new(10.0, -10.0),
                DVec2::new(10.0, 10.0),
                DVec2::new(0.0, 10.0),
            ]],
            pattern: Some((45.0, 2.0)),
        };
        let region = ClipRegion::Circle {
            center: DVec2::ZERO,
            radius: 5.0,
        };
        let half_disc = 0.5 * PI * 25.0;
        let cut = area.clipped(&region, true);
        let [Prim::Area { loops, .. }] = cut.as_slice() else {
            panic!("{cut:?}")
        };
        assert_eq!(loops.len(), 1);
        let a = signed_area(&loops[0]).abs();
        assert!((a - half_disc).abs() < 0.05, "{a}");
        let rest = area.clipped(&region, false);
        let [Prim::Area { loops, .. }] = rest.as_slice() else {
            panic!("{rest:?}")
        };
        let a: f64 = loops.iter().map(|l| signed_area(l).abs()).sum();
        assert!((a - (200.0 - half_disc)).abs() < 0.05, "{a}");
    }

    #[test]
    fn a_polyline_through_a_breakout_is_cut_in_two() {
        let region = ClipRegion::Polygon(vec![
            DVec2::new(2.0, -1.0),
            DVec2::new(4.0, -1.0),
            DVec2::new(4.0, 1.0),
            DVec2::new(2.0, 1.0),
        ]);
        let line = Prim::Polyline {
            points: vec![
                DVec2::new(0.0, 0.0),
                DVec2::new(3.0, 0.0),
                DVec2::new(6.0, 0.0),
            ],
            closed: false,
        };
        assert_eq!(line.clipped(&region, false).len(), 2);
        assert_eq!(line.clipped(&region, true).len(), 1);
    }
}
