// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places and rounds of a part its views show, and the sizes that fix
//! them.
//!
//! A place is told by its distance along a direction of the model, so the
//! width in the front view and the same width in the view from above are one.
//! The edges square to a direction, the centres of whole rounds and the axes
//! of cylinders seen from the side are places; the centre of a fillet is
//! none.

use super::levels::{Added, Equations};
use super::{Finding, Given, GivenSize, SAME};
use crate::drawing::{CachedKind, CachedPrim, Drawing, ItemId, View};
use crate::drawing_annot::{AnnotKind, TableContent};
use crate::drawing_dim::{DimKind, Dimension, GeomRef};
use crate::drawing_dim_look::StoredFrame;
use crate::drawing_hole::HoleSource;
use crate::drawing_true::outlines_of_one_face;
use glam::{DVec2, DVec3};
use kangal_kernel::hlr::silhouette_of;
use std::f64::consts::{PI, TAU};

/// Two directions within this of square or parallel are so.
const TURN: f64 = 1e-6;

fn v2(p: [f64; 2]) -> DVec2 {
    DVec2::from_array(p)
}

/// Where something was seen: its view, and its line there.
type Mark = (ItemId, [[f64; 2]; 2]);

/// The places along one direction.
struct Course {
    along: DVec3,
    at: Vec<f64>,
    /// `None`: only a dimension speaks of it.
    marks: Vec<Option<Mark>>,
    /// Equations by the shape itself.
    shape: Vec<Vec<(usize, f64)>>,
    /// Lengths: which item says so, between which places, how much.
    sizes: Vec<(ItemId, [usize; 2], f64)>,
}

impl Course {
    fn place(&mut self, at: f64, mark: Option<Mark>) -> usize {
        match self.at.iter().position(|a| (a - at).abs() <= SAME) {
            Some(i) => {
                if self.marks[i].is_none() {
                    self.marks[i] = mark;
                }
                i
            }
            None => {
                self.at.push(at);
                self.marks.push(mark);
                self.at.len() - 1
            }
        }
    }

    fn find(&self, at: f64) -> Option<usize> {
        self.at.iter().position(|a| (a - at).abs() <= SAME)
    }

    fn size(&mut self, item: ItemId, a: f64, b: f64, said: f64) {
        let (i, j) = (self.place(a, None), self.place(b, None));
        if i != j {
            let said = if b < a { -said } else { said };
            self.sizes.push((item, [i, j], said));
        }
    }
}

/// A whole round or an arc, with its centre in the model.
struct Round {
    centre: DVec3,
    normal: DVec3,
    radius: f64,
    whole: bool,
    view: ItemId,
    at: [f64; 2],
}

struct Sizes {
    courses: Vec<Course>,
    rounds: Vec<Round>,
    /// Radii something gives a size.
    sized: Vec<f64>,
}

/// `d` or its opposite, whichever the same line always gives, and whether it
/// was turned.
fn canonical(d: DVec3) -> (DVec3, f64) {
    let first = d.to_array().into_iter().find(|x| x.abs() > TURN);
    let sign = if first.is_some_and(|x| x < 0.0) {
        -1.0
    } else {
        1.0
    };
    (d * sign, sign)
}

fn space(v: &View, p: DVec2) -> DVec3 {
    let f = v.frame.view_frame();
    f.origin + f.x * p.x + f.y * p.y
}

fn heading(v: &View, d: DVec2) -> DVec3 {
    let f = v.frame.view_frame();
    (f.x * d.x + f.y * d.y).normalize_or_zero()
}

impl Sizes {
    fn course(&mut self, along: DVec3) -> &mut Course {
        let (along, _) = canonical(along);
        let found = (self.courses.iter()).position(|c| c.along.cross(along).length() < TURN);
        let i = found.unwrap_or_else(|| {
            self.courses.push(Course {
                along,
                at: Vec::new(),
                marks: Vec::new(),
                shape: Vec::new(),
                sizes: Vec::new(),
            });
            self.courses.len() - 1
        });
        &mut self.courses[i]
    }

    /// The place of point `p` of `v` along `d`, both in its plane.
    fn place(&mut self, v: &View, d: DVec2, p: DVec2, mark: Option<Mark>) {
        let at = space(v, p);
        let c = self.course(heading(v, d));
        let along = c.along;
        c.place(at.dot(along), mark);
    }

    /// `item` says that `p` and `q` of `v` are `said` apart along `d`.
    fn length(&mut self, item: ItemId, v: &View, d: DVec2, [p, q]: [DVec2; 2], said: f64) {
        let (p, q) = (space(v, p), space(v, q));
        let c = self.course(heading(v, d));
        let along = c.along;
        c.size(item, p.dot(along), q.dot(along), said);
    }

    fn sized(&mut self, radius: f64) {
        if !self.sized.iter().any(|r| (r - radius).abs() <= SAME) {
            self.sized.push(radius);
        }
    }
}

/// Is the line from `a` to `b` one of a hole told by a note: within its walls,
/// seen from the side?
fn in_hole(v: &View, holes: &[&HoleSource], a: DVec2, b: DVec2) -> bool {
    let f = v.frame.view_frame();
    let look = f.look().normalize_or_zero();
    holes.iter().any(|h| {
        let widest = h.spec.radii().into_iter().fold(0.0, f64::max) + SAME;
        h.places.iter().any(|[top, dir]| {
            let o = f.to_plane(*top);
            let along = (f.to_plane(*top + *dir) - o).normalize_or_zero();
            // The tip of the drill lies below the depth.
            let deep = h.reach + 2.0 * widest;
            let within = |p: DVec2| {
                let p = p - o;
                p.perp_dot(along).abs() <= widest && (-SAME..=deep).contains(&p.dot(along))
            };
            dir.dot(look).abs() < TURN && within(a) && within(b)
        })
    })
}

/// The edges and rounds `v` shows.
fn shown(s: &mut Sizes, v: &View, noted: &[&HoleSource]) {
    let normal = v.frame.view_frame().look().normalize_or_zero();
    // The two outlines of a cylinder seen from the side, by its face.
    let mut outlines: Vec<([usize; 2], DVec2, DVec2)> = Vec::new();
    // The slant of a line that a dimension tells needs no place at its ends.
    let slants: Vec<[usize; 2]> = (v.dimensions.iter())
        .filter(|d| matches!(d.kind, DimKind::Angle | DimKind::Slope | DimKind::Taper))
        .flat_map(|d| d.refs.iter().map(|r| r.edge))
        .collect();
    for e in &v.cache.edges {
        let Some(source) = e.source.filter(|_| e.kind != CachedKind::Smooth) else {
            continue;
        };
        if !e.visible && !v.hidden_lines {
            continue;
        }
        match &e.prim {
            CachedPrim::Line { a, b } => {
                let mark = Some((v.id, [*a, *b]));
                let (a, b) = (v2(*a), v2(*b));
                let Some(d) = (b - a).try_normalize() else {
                    continue;
                };
                if in_hole(v, noted, a, b) {
                    continue;
                }
                if d.y.abs() < TURN {
                    s.place(v, DVec2::Y, a, mark);
                } else if d.x.abs() < TURN {
                    s.place(v, DVec2::X, a, mark);
                } else if !slants.contains(&source) {
                    for p in [a, b] {
                        let mark = Some((v.id, [p.to_array(); 2]));
                        s.place(v, DVec2::X, p, mark);
                        s.place(v, DVec2::Y, p, mark);
                    }
                }
                if let Some((face, _)) = silhouette_of(source[1]) {
                    outlines.push(([source[0], face], a, d));
                }
            }
            CachedPrim::Circle { center, radius } => {
                let c = v2(*center);
                let mark = Some((v.id, [*center; 2]));
                s.place(v, DVec2::X, c, mark);
                s.place(v, DVec2::Y, c, mark);
                s.rounds.push(Round {
                    centre: space(v, c),
                    normal,
                    radius: *radius,
                    whole: true,
                    view: v.id,
                    at: *center,
                });
            }
            CachedPrim::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let c = v2(*center);
                if (end - start).rem_euclid(TAU) > PI - 1e-3 {
                    let mark = Some((v.id, [*center; 2]));
                    s.place(v, DVec2::X, c, mark);
                    s.place(v, DVec2::Y, c, mark);
                }
                s.rounds.push(Round {
                    centre: space(v, c),
                    normal,
                    radius: *radius,
                    whole: false,
                    view: v.id,
                    at: *center,
                });
            }
            CachedPrim::Polyline { .. } => {}
        }
    }
    // The axis lies in the middle of the two outlines.
    for (i, (face, a, d)) in outlines.iter().enumerate() {
        let across = d.perp();
        for (other, b, e) in &outlines[i + 1..] {
            if face != other || d.perp_dot(*e).abs() > TURN {
                continue;
            }
            let (p, q) = (space(v, *a), space(v, *b));
            let c = s.course(heading(v, across));
            let (p, q) = (p.dot(c.along), q.dot(c.along));
            if (p - q).abs() > SAME {
                let terms = [(p, 0.5), (q, 0.5), ((p + q) / 2.0, -1.0)];
                let row = terms.map(|(at, k)| (c.place(at, None), k)).to_vec();
                if !c.shape.contains(&row) {
                    c.shape.push(row);
                }
            }
        }
    }
}

/// The two ends of the line dimension `d` is over.
fn ends(r: &GeomRef) -> Option<[DVec2; 2]> {
    r.line().map(<[DVec2; 2]>::from)
}

/// What dimension `d` of `v` gives.
fn said(s: &mut Sizes, v: &View, d: &Dimension) {
    let words = v.words();
    if d.lost || d.look.frame == StoredFrame::Reference || d.is_apart(&v.cache) {
        return;
    }
    let circle = d.refs.first().and_then(GeomRef::circle);
    match d.kind {
        DimKind::Linear { .. } => {
            let (Some((p, q, way)), Some(value)) = (d.linear_frame(), d.given(&words)) else {
                return;
            };
            s.length(d.id, v, way, [p, q], value);
            if let [a, b] = d.refs.as_slice() {
                if outlines_of_one_face(a, b) {
                    s.sized(value / 2.0);
                }
            }
            // The side of a round is as far from its centre as it is large.
            for r in d.refs.iter().filter(|r| r.point.is_some()) {
                let (CachedPrim::Circle { center, .. } | CachedPrim::Arc { center, .. }) = &r.last
                else {
                    continue;
                };
                let (p, c) = (space(v, r.point()), space(v, v2(*center)));
                let course = s.course(heading(v, way));
                let (p, c) = (p.dot(course.along), c.dot(course.along));
                if (p - c).abs() > SAME {
                    let row = vec![(course.place(c, None), -1.0), (course.place(p, None), 1.0)];
                    course.shape.push(row);
                }
            }
        }
        DimKind::Chained { .. } | DimKind::Cumulated { .. } | DimKind::Stacked { .. } => {
            let Some((_, _, way)) = d.linear_frame() else {
                return;
            };
            let points: Vec<DVec2> = d.refs.iter().map(GeomRef::point).collect();
            for (i, w) in points.windows(2).enumerate() {
                let from = match d.kind {
                    DimKind::Chained { .. } => w[0],
                    _ => points[0],
                };
                let to = points[i + 1];
                s.length(d.id, v, way, [from, to], (to - from).dot(way).abs());
            }
        }
        DimKind::Radius | DimKind::Diameter => {
            let (Some((c, r)), Some(value)) = (circle, d.given(&words)) else {
                return;
            };
            s.sized(r);
            let across = if d.kind == DimKind::Diameter {
                value
            } else {
                2.0 * value
            };
            round_size(s, d.id, space(v, c), v.frame.view_frame().look(), r, across);
        }
        DimKind::Chamfer => {
            if let Some(ends) = d.refs.first().and_then(ends) {
                for way in [DVec2::X, DVec2::Y] {
                    let by = (ends[1] - ends[0]).dot(way).abs();
                    s.length(d.id, v, way, ends, by);
                }
            }
        }
        DimKind::Angle | DimKind::Slope | DimKind::Taper | DimKind::Curve => {}
    }
}

/// `item` says that the round about `c` is `across` wide: its two sides, where
/// another view shows them.
fn round_size(s: &mut Sizes, item: ItemId, c: DVec3, normal: DVec3, r: f64, across: f64) {
    let normal = normal.normalize_or_zero();
    for course in &mut s.courses {
        if course.along.dot(normal).abs() > TURN {
            continue;
        }
        let at = c.dot(course.along);
        if let (Some(i), Some(j)) = (course.find(at - r), course.find(at + r)) {
            course.sizes.push((item, [i, j], across));
        }
    }
}

/// `item` gives the places of `points` of `v` from the first of them.
fn positions(s: &mut Sizes, item: ItemId, v: &View, points: &[DVec2]) {
    let Some((from, others)) = points.split_first() else {
        return;
    };
    for to in others {
        for way in [DVec2::X, DVec2::Y] {
            s.length(item, v, way, [*from, *to], (*to - *from).dot(way).abs());
        }
    }
}

/// The holes of `holes` that a note of `views` or a hole table of `d` with
/// their sizes tells.
fn noted<'a>(d: &Drawing, views: &[&View], holes: &'a [HoleSource]) -> Vec<&'a HoleSource> {
    let mut names: Vec<&str> = Vec::new();
    for a in views.iter().flat_map(|v| &v.annotations) {
        if let AnnotKind::HoleNote { hole, .. } = &a.kind {
            names.push(&hole.feature);
        }
    }
    for t in d.sheets.iter().flat_map(|s| &s.tables) {
        if let TableContent::Holes { view, rows, .. } = &t.content {
            if views.iter().any(|v| v.id == *view) {
                let of = rows.iter().filter_map(|r| r.hole.as_ref());
                names.extend(of.map(|h| h.feature.as_str()));
            }
        }
    }
    let told = |h: &&HoleSource| names.contains(&h.spec.feature.as_str());
    holes.iter().filter(told).collect()
}

/// The sizes `views` of document `source` leave out or give twice.
pub(super) fn sizes(
    d: &Drawing,
    source: &str,
    views: &[&View],
    holes: &[HoleSource],
) -> Vec<Finding> {
    let mut s = Sizes {
        courses: Vec::new(),
        rounds: Vec::new(),
        sized: Vec::new(),
    };
    let noted = noted(d, views, holes);
    for v in views {
        shown(&mut s, v, &noted);
    }
    for h in &noted {
        for r in h.spec.radii() {
            s.sized(r);
        }
        s.sized(h.spec.diameter / 2.0);
    }
    for v in views {
        for x in &v.dimensions {
            said(&mut s, v, x);
        }
        for a in &v.annotations {
            if let AnnotKind::Coordinate { target } = &a.kind {
                positions(&mut s, a.id, v, &[v.model_origin(), target.point()]);
            }
        }
        for t in d.sheets.iter().flat_map(|s| &s.tables) {
            let (origin, places): (_, Vec<DVec2>) = match &t.content {
                TableContent::Holes {
                    view,
                    origin,
                    rows,
                    look,
                } if *view == v.id && !look.by_kind => {
                    for r in rows {
                        s.sized(r.diameter / 2.0);
                    }
                    (origin, rows.iter().map(|r| v2(r.center)).collect())
                }
                TableContent::Points { view, origin, rows } if *view == v.id => {
                    (origin, rows.iter().map(|r| r.point.point()).collect())
                }
                _ => continue,
            };
            let points: Vec<DVec2> = std::iter::once(v2(*origin)).chain(places).collect();
            positions(&mut s, t.id, v, &points);
        }
    }
    equal_rounds(&mut s);
    let is_given = |what: &GivenSize| d.given.iter().any(|g| g.is(source, what));
    let mut out = Vec::new();
    for c in &s.courses {
        course_findings(c, source, &is_given, &mut out);
    }
    out.extend(unsized_rounds(&s, source, &is_given));
    out
}

/// One size says how large all rounds of its radius are: where the sides of
/// one are seen, they are as far apart.
fn equal_rounds(s: &mut Sizes) {
    let Sizes {
        courses,
        rounds,
        sized,
    } = s;
    for r in rounds.iter().filter(|r| r.whole) {
        if !sized.iter().any(|x| (x - r.radius).abs() <= SAME) {
            continue;
        }
        for c in courses.iter_mut() {
            if c.along.dot(r.normal).abs() > TURN {
                continue;
            }
            let at = r.centre.dot(c.along);
            let sides = (c.find(at - r.radius), c.find(at + r.radius));
            if let (Some(i), Some(j)) = sides {
                // The one a dimension is on says so itself.
                let own = |x: &(ItemId, [usize; 2], f64)| x.1 == [i, j] || x.1 == [j, i];
                let row = vec![(i, -1.0), (j, 1.0)];
                if !c.sizes.iter().any(own) && !c.shape.contains(&row) {
                    c.shape.push(row);
                }
            }
        }
    }
}

fn course_findings(
    c: &Course,
    source: &str,
    is_given: &dyn Fn(&GivenSize) -> bool,
    out: &mut Vec<Finding>,
) {
    let n = c.at.len();
    let mut e = Equations::default();
    let value = |row: &[(usize, f64)]| row.iter().map(|(i, k)| c.at[*i] * k).sum::<f64>();
    for row in &c.shape {
        e.add(n, None, row, value(row));
    }
    for (k, (_, [i, j], said)) in c.sizes.iter().enumerate() {
        let Added::Known { with, off } = e.add(n, Some(k), &[(*i, -1.0), (*j, 1.0)], *said) else {
            continue;
        };
        let mut items: Vec<ItemId> = Vec::new();
        for k in with {
            let item = c.sizes[k].0;
            if !items.contains(&item) {
                items.push(item);
            }
        }
        items.sort_unstable();
        let known = |f: &Finding| matches!(f, Finding::Twice { items: x, .. } if *x == items);
        if items.len() > 1 && !out.iter().any(known) {
            let off = if off.abs() > SAME { off.abs() } else { 0.0 };
            out.push(Finding::Twice { items, off });
        }
    }
    let [x, y, z] = c.along.to_array();
    let hub = e.hub(n);
    for i in e.open(n, hub) {
        let Some((view, mark)) = c.marks[i] else {
            continue;
        };
        let what = GivenSize::Place {
            along: [x, y, z],
            at: c.at[i],
        };
        if is_given(&what) {
            continue;
        }
        out.push(Finding::NoPlace {
            view,
            mark,
            from: (c.at[i] - c.at[hub]).abs(),
            given: Given {
                source: source.to_owned(),
                what,
            },
        });
    }
}

fn unsized_rounds(s: &Sizes, source: &str, is_given: &dyn Fn(&GivenSize) -> bool) -> Vec<Finding> {
    let mut out: Vec<(&Round, Vec<DVec3>)> = Vec::new();
    for r in &s.rounds {
        let same = |x: &f64| (x - r.radius).abs() <= SAME;
        if s.sized.iter().any(same) || is_given(&GivenSize::Radius(r.radius)) {
            continue;
        }
        // Both rims of a hole, and the two halves of a cut one, are one.
        let axis = |c: &DVec3| (*c - r.centre).cross(r.normal).length() <= SAME;
        match out.iter_mut().find(|(x, _)| same(&x.radius)) {
            Some((_, at)) if at.iter().any(axis) => {}
            Some((_, at)) => at.push(r.centre),
            None => out.push((r, vec![r.centre])),
        }
    }
    let finding = |(r, at): (&Round, Vec<DVec3>)| Finding::NoSize {
        view: r.view,
        at: r.at,
        radius: r.radius,
        count: at.len(),
        given: Given {
            source: source.to_owned(),
            what: GivenSize::Radius(r.radius),
        },
    };
    out.into_iter().map(finding).collect()
}

#[cfg(test)]
mod tests {
    use super::super::check;
    use super::*;
    use crate::drawing::ViewCache;
    use crate::drawing_dim::{reference_to, DimOrientation};
    use crate::drawing_source::Sources;
    use crate::test_view::{edge, line, view};

    /// A plate 80 x 40 with steps at x = 20 and 50, and a hole at (65, 20).
    fn plate() -> View {
        let upright = |n: usize, x: f64| edge(n, line((x, 0.0), (x, 40.0)));
        let level = |n: usize, y: f64| edge(n, line((0.0, y), (80.0, y)));
        view(ViewCache {
            edges: vec![
                upright(0, 0.0),
                upright(1, 20.0),
                upright(2, 50.0),
                upright(3, 80.0),
                level(4, 0.0),
                level(5, 40.0),
                edge(
                    6,
                    CachedPrim::Circle {
                        center: [65.0, 20.0],
                        radius: 4.0,
                    },
                ),
            ],
            ..Default::default()
        })
    }

    struct Sheet {
        view: View,
        next: ItemId,
    }

    impl Sheet {
        fn size(&mut self, kind: DimKind, edges: &[usize]) -> &mut Dimension {
            let v = &self.view;
            let of = |n: &usize| reference_to(v, &v.cache.edges[*n]).unwrap();
            let refs = edges.iter().map(of).collect();
            self.next += 1;
            let d = Dimension::new(self.next, kind, refs, DVec2::new(30.0, -10.0));
            self.view.dimensions.push(d);
            self.view.dimensions.last_mut().unwrap()
        }

        fn length(&mut self, a: usize, b: usize) -> &mut Dimension {
            let orientation = DimOrientation::Auto;
            self.size(DimKind::Linear { orientation }, &[a, b])
        }

        fn found(&self) -> Vec<Finding> {
            let mut d = Drawing::new();
            d.sheets[0].views = vec![self.view.clone()];
            check(&d, &Sources::default())
        }
    }

    /// All sizes but the place of the step at 50.
    fn nearly() -> Sheet {
        let mut s = Sheet {
            view: plate(),
            next: 10,
        };
        s.length(0, 1);
        s.length(0, 3);
        s.length(4, 5);
        s.length(4, 6);
        s.length(6, 3);
        s.size(DimKind::Diameter, &[6]);
        s
    }

    #[test]
    fn the_one_size_missing_is_named_and_closed_when_given() {
        let mut s = nearly();
        let found = s.found();
        let [Finding::NoPlace { mark, from, .. }] = found.as_slice() else {
            panic!("{found:?}")
        };
        assert!((from - 50.0).abs() < 1e-9 && mark[0][0] == 50.0);
        s.length(1, 2);
        assert_eq!(s.found(), []);
    }

    #[test]
    fn a_closed_chain_names_its_members_and_by_how_much_they_are_off() {
        let mut s = nearly();
        s.length(1, 2);
        s.length(2, 3);
        let found = s.found();
        assert_eq!(
            found,
            [Finding::Twice {
                items: vec![11, 12, 17, 18],
                off: 0.0
            }]
        );
        // 31 typed for 30.
        s.view.dimensions.last_mut().unwrap().value = Some("31".into());
        let found = s.found();
        assert!(matches!(found[0], Finding::Typed { item: 18, .. }));
        assert!(matches!(found[1], Finding::Twice { off, .. } if (off - 1.0).abs() < 1e-9));
        // In brackets it closes nothing.
        let last = s.view.dimensions.last_mut().unwrap();
        last.value = None;
        last.look.frame = StoredFrame::Reference;
        assert_eq!(s.found(), []);
    }

    #[test]
    fn a_round_without_a_size_is_named_once_and_can_be_ticked() {
        let mut s = nearly();
        s.length(1, 2);
        s.view
            .dimensions
            .retain(|d| !matches!(d.kind, DimKind::Diameter));
        let found = s.found();
        let [Finding::NoSize {
            radius,
            count,
            given,
            ..
        }] = found.as_slice()
        else {
            panic!("{found:?}")
        };
        assert_eq!((*radius, *count), (4.0, 1));
        let mut d = Drawing::new();
        d.sheets[0].views = vec![s.view.clone()];
        d.given = vec![given.clone()];
        assert_eq!(check(&d, &Sources::default()), []);
    }

    /// A pin from the side: its diameter between the two outlines says where
    /// both are, and its axis.
    #[test]
    fn a_diameter_across_two_outlines_ties_them_to_the_axis() {
        use kangal_kernel::hlr::silhouette_source;
        let out = |k: usize, y: f64| edge(silhouette_source(3, k), line((0.0, y), (30.0, y)));
        let mut s = Sheet {
            view: view(ViewCache {
                edges: vec![
                    out(0, 5.0),
                    out(1, -5.0),
                    edge(0, line((0.0, -5.0), (0.0, 5.0))),
                    edge(1, line((30.0, -5.0), (30.0, 5.0))),
                ],
                ..Default::default()
            }),
            next: 10,
        };
        s.length(2, 3);
        assert_eq!(s.found().len(), 1);
        s.length(0, 1).prefix = "Ø".into();
        assert_eq!(s.found(), []);
    }
}
