// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch analysis: which profiles a sketch forms and what keeps them from
//! being usable (Sketch Analysis). Pure: a sketch in, a report out.
//!
//! **Joined means what the feature builder means.** Pad (`build::pad_shape`)
//! chains the standard elements with `profile::find_loops`, which joins two
//! ends when they lie within [`SKETCH_TOL`] of each other. Coincidence
//! constraints are not consulted there: the solver has already moved
//! coincident ends onto each other, so a coincidence shows as equal
//! coordinates. This module uses the same rule and the same `find_loops` for
//! the closed profiles, so `Analysis::usable` and "Pad succeeds" agree.
//!
//! Construction geometry and the axis are not part of the profile and are
//! ignored (`Sketch::profile_elements`).

pub use crate::build::SKETCH_TOL;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::geom2;
use crate::sketch::{ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_kernel::profile::{self, arc_sweep, Curve2};
use std::f64::consts::TAU;

/// Two ends further apart than [`SKETCH_TOL`] but not further than this (mm)
/// look joined on the screen without being so: a near gap. 0.01 mm is ten
/// thousand times the joining tolerance, smaller than anything drawn on
/// purpose at a normal zoom, and still far below the 0.1 mm a user places
/// points with when snapping to the grid is off.
pub const GAP_TOL: f64 = 0.01;

/// What is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProblemKind {
    /// A chain of standard elements that does not close: its open ends.
    OpenProfile,
    /// A standard element that touches no other (a lone line, arc or point).
    Isolated,
    /// More than two element ends meet at one point.
    Branching,
    /// An end lies on the inside of another element without being joined.
    TJunction,
    /// Elements of one profile cross away from their shared ends.
    SelfIntersection,
    /// Elements of different profiles cross.
    CrossingProfiles,
    /// Two elements run along the same carrier over some length.
    Overlap,
    /// Two ends closer than [`GAP_TOL`] but not joined.
    NearGap,
    /// A zero-length line, a collapsed arc, a circle without radius.
    Degenerate,
}

impl ProblemKind {
    pub const ALL: [ProblemKind; 9] = [
        ProblemKind::OpenProfile,
        ProblemKind::Isolated,
        ProblemKind::Branching,
        ProblemKind::TJunction,
        ProblemKind::SelfIntersection,
        ProblemKind::CrossingProfiles,
        ProblemKind::Overlap,
        ProblemKind::NearGap,
        ProblemKind::Degenerate,
    ];

    /// The name used in reports for programs (MCP).
    pub fn id(self) -> &'static str {
        match self {
            ProblemKind::OpenProfile => "open_profile",
            ProblemKind::Isolated => "isolated",
            ProblemKind::Branching => "branching",
            ProblemKind::TJunction => "t_junction",
            ProblemKind::SelfIntersection => "self_intersection",
            ProblemKind::CrossingProfiles => "crossing_profiles",
            ProblemKind::Overlap => "overlap",
            ProblemKind::NearGap => "near_gap",
            ProblemKind::Degenerate => "degenerate",
        }
    }

    /// The i18n key of its name.
    pub fn key(self) -> &'static str {
        match self {
            ProblemKind::OpenProfile => "problem_open_profile",
            ProblemKind::Isolated => "problem_isolated",
            ProblemKind::Branching => "problem_branching",
            ProblemKind::TJunction => "problem_t_junction",
            ProblemKind::SelfIntersection => "problem_self_intersection",
            ProblemKind::CrossingProfiles => "problem_crossing_profiles",
            ProblemKind::Overlap => "problem_overlap",
            ProblemKind::NearGap => "problem_near_gap",
            ProblemKind::Degenerate => "problem_degenerate",
        }
    }
}

/// A connected chain of standard elements.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// The elements, in chain order for a closed profile.
    pub elements: Vec<ElementId>,
    pub closed: bool,
    /// For an open profile, its ends that touch nothing.
    pub open_ends: Vec<(Ref, DVec2)>,
    /// How many closed profiles contain this one: 0 for an outer boundary,
    /// 1 for a hole, 2 for an island in a hole. Nested profiles are valid.
    pub depth: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub kind: ProblemKind,
    /// The elements concerned, in id order.
    pub elements: Vec<ElementId>,
    /// The points concerned (open ends, the two ends of a gap, a crossing).
    /// The `Ref` is the end it stands for, `None` for a crossing.
    pub points: Vec<(Option<Ref>, DVec2)>,
    /// Where to look.
    pub at: DVec2,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    pub profiles: Vec<Profile>,
    pub problems: Vec<Problem>,
    /// Ends of standard lines and arcs that no other end touches.
    pub open_ends: usize,
    /// The point elements (standard or construction) of a sketch whose points
    /// place a feature (`places_by_points`: a Hole's positioning sketch, a User
    /// Pattern's positions sketch); 0 for any other sketch. Set by `analyse_in`
    /// only.
    pub positions: usize,
}

impl Analysis {
    pub fn closed_profiles(&self) -> usize {
        self.profiles.iter().filter(|p| p.closed).count()
    }

    /// Is something wrong that leaving the Sketcher should point out (the
    /// status note of Exit Workbench)? A sketch that is one open chain and
    /// nothing else (a line, a polyline, an arc) is what Stiffener, Rib and
    /// Slot center curves and Multi-sections guides take: its open ends are not
    /// a problem there. Every other problem is, and so are open ends beside a
    /// closed profile or a second chain.
    pub fn worth_a_note(&self) -> bool {
        let lone_chain = matches!(&self.profiles[..], [p] if !p.closed);
        self.problems.iter().any(|p| {
            let open_end = p.kind == ProblemKind::OpenProfile
                // A lone line or arc (two ends), not a lone point.
                || (p.kind == ProblemKind::Isolated && p.points.len() == 2);
            !(lone_chain && open_end)
        })
    }

    /// Does the sketch hold a closed profile, so that Pad (which takes every
    /// closed profile and ignores the rest) works? Not when a profile crosses
    /// itself: Pad refuses that by the crossing ([`crossing`]).
    pub fn usable(&self) -> bool {
        self.closed_profiles() > 0 && self.count(ProblemKind::SelfIntersection) == 0
    }

    /// The first place where a profile crosses itself.
    pub fn crossing(&self) -> Option<&Problem> {
        self.problems
            .iter()
            .find(|p| p.kind == ProblemKind::SelfIntersection)
    }

    /// Is the sketch usable for what it is for: a closed profile, or, in a
    /// sketch whose points place a feature, a point (a Hole's positioning
    /// sketch needs nothing but its point).
    pub fn usable_for_use(&self) -> bool {
        self.usable() || self.positions > 0
    }

    pub fn count(&self, kind: ProblemKind) -> usize {
        self.problems.iter().filter(|p| p.kind == kind).count()
    }

    /// The kinds present with their counts, in `ProblemKind::ALL` order.
    pub fn counts(&self) -> Vec<(ProblemKind, usize)> {
        ProblemKind::ALL
            .iter()
            .map(|&k| (k, self.count(k)))
            .filter(|c| c.1 > 0)
            .collect()
    }
}

impl Problem {
    /// The elements "Set to Construction" and "Delete" act on: everything of
    /// an open profile, an isolated or collapsed element, the duplicate of an
    /// overlap (the newer element), the loose end of a T-junction. The other
    /// kinds are decided by the user with the modify tools.
    pub fn targets(&self) -> Vec<ElementId> {
        match self.kind {
            ProblemKind::OpenProfile | ProblemKind::Isolated | ProblemKind::Degenerate => {
                self.elements.clone()
            }
            ProblemKind::Overlap => self.elements.last().copied().into_iter().collect(),
            ProblemKind::TJunction => self.elements.first().copied().into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Can "Close" repair it: an open profile with two open ends (a line
    /// between them) or a near gap (a coincidence).
    pub fn can_close(&self) -> bool {
        matches!(self.kind, ProblemKind::OpenProfile | ProblemKind::NearGap)
            && self.points.len() == 2
            && self.points.iter().all(|p| p.0.is_some())
            && self.elements.len() >= 2
    }

    /// The box to show for it, with room around (sketch coordinates).
    pub fn bounds(&self, sketch: &Sketch) -> (DVec2, DVec2) {
        let pts: Vec<DVec2> = self.points.iter().map(|p| p.1).chain([self.at]).collect();
        bounds(sketch, &self.elements, &pts)
    }
}

/// The box around `elements` and `points`, with room around it (sketch
/// coordinates): what the view shows to look at them.
pub fn bounds(sketch: &Sketch, elements: &[ElementId], points: &[DVec2]) -> (DVec2, DVec2) {
    let mut pts: Vec<DVec2> = points.to_vec();
    for id in elements {
        if let Some(e) = sketch.element(*id) {
            pts.extend(e.curve.polyline());
        }
    }
    let lo = pts.iter().fold(DVec2::splat(f64::MAX), |a, p| a.min(*p));
    let hi = pts.iter().fold(DVec2::splat(f64::MIN), |a, p| a.max(*p));
    let pad = ((hi - lo).max_element() * 0.25).max(5.0);
    (lo - DVec2::splat(pad), hi + DVec2::splat(pad))
}

/// Is the element no edge of a profile: `find_loops` skips it silently. NaN
/// counts as degenerate, hence the negated comparisons.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn degenerate(curve: &Curve2) -> bool {
    match *curve {
        Curve2::Line { a, b } => !(a.distance(b) > SKETCH_TOL),
        Curve2::Circle { radius, .. } => !(radius > SKETCH_TOL),
        Curve2::Arc { center, start, end } => {
            let sweep = arc_sweep(center, start, end);
            !(start.distance(center) > SKETCH_TOL
                && start.distance(end) > SKETCH_TOL
                && sweep.is_finite())
        }
        Curve2::Point { .. } => false,
        Curve2::Spline { .. } | Curve2::Ellipse { .. } => curve.exact_curve().is_none(),
    }
}

/// The two ends of a line or arc.
fn ends(curve: &Curve2) -> Option<[DVec2; 2]> {
    match *curve {
        Curve2::Line { a, b } => Some([a, b]),
        Curve2::Arc { start, end, .. } => Some([start, end]),
        Curve2::Spline {
            ref points,
            closed: false,
            ..
        } => Some([*points.first()?, *points.last()?]),
        Curve2::Ellipse { arc, .. } => arc,
        _ => None,
    }
}

struct Active {
    id: ElementId,
    curve: Curve2,
}

/// An end of an active element, and the cluster of ends joined to it.
struct End {
    element: usize,
    at: Ref,
    p: DVec2,
    cluster: usize,
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra != rb {
        parent[ra.max(rb)] = ra.min(rb);
    }
}

fn mid(a: DVec2, b: DVec2) -> DVec2 {
    (a + b) / 2.0
}

fn sorted(mut ids: Vec<ElementId>) -> Vec<ElementId> {
    ids.sort();
    ids.dedup();
    ids
}

/// How far two elements overlap along one carrier, and the middle of the
/// overlap; `None` when they share no more than a point (within `SKETCH_TOL`).
fn overlap(a: &Curve2, b: &Curve2) -> Option<DVec2> {
    match (a.clone(), b.clone()) {
        (Curve2::Line { a: p, b: q }, Curve2::Line { a: r, b: s }) => {
            let len = p.distance(q);
            let d = (q - p) / len;
            let across = |x: DVec2| (x - p).perp_dot(d).abs();
            if across(r) > SKETCH_TOL || across(s) > SKETCH_TOL {
                return None;
            }
            let (t0, t1) = ((r - p).dot(d), (s - p).dot(d));
            let (lo, hi) = (t0.min(t1).max(0.0), t0.max(t1).min(len));
            (hi - lo > SKETCH_TOL).then(|| p + d * ((lo + hi) / 2.0))
        }
        (x, y) => {
            let ((c1, r1), (c2, r2)) = (geom2::circle_of(&x)?, geom2::circle_of(&y)?);
            if c1.distance(c2) > SKETCH_TOL || (r1 - r2).abs() > SKETCH_TOL {
                return None;
            }
            // Angular intervals (start, length) on the shared circle.
            let interval = |c: &Curve2| match *c {
                Curve2::Arc { center, start, end } => (
                    (start - center).to_angle().rem_euclid(TAU),
                    arc_sweep(center, start, end),
                ),
                _ => (0.0, TAU),
            };
            let ((s1, l1), (s2, l2)) = (interval(&x), interval(&y));
            let mut best = (0.0, 0.0);
            for k in [-1.0, 0.0, 1.0] {
                let (lo, hi) = (s1.max(s2 + k * TAU), (s1 + l1).min(s2 + k * TAU + l2));
                if hi - lo > best.0 {
                    best = (hi - lo, (lo + hi) / 2.0);
                }
            }
            (best.0 * r1 > SKETCH_TOL).then(|| c1 + DVec2::from_angle(best.1) * r1)
        }
    }
}

/// Does a feature of `doc` take its positions from the points of sketch
/// `id`: a Hole's positioning sketch, a User Pattern's positions sketch.
pub fn places_by_points(doc: &Document, id: FeatureId) -> bool {
    doc.state.features.iter().any(|f| match &f.kind {
        FeatureKind::Hole(h) => h.sketch == id,
        FeatureKind::UserPattern(p) => p.places.is_none() && p.positions == Some(id),
        _ => false,
    })
}

/// Like `analyse`, for sketch `id` of `doc`: in a sketch whose points place a
/// feature (`places_by_points`), a lone point is what the sketch is for, not an
/// isolated element. `None`: no such sketch.
pub fn analyse_in(doc: &Document, id: FeatureId) -> Option<Analysis> {
    let sketch = doc.sketch(id)?;
    let mut analysis = analyse(sketch);
    if places_by_points(doc, id) {
        analysis.positions = sketch
            .elements
            .iter()
            .filter(|e| matches!(e.curve, SketchEntity::Point { .. }))
            .count();
        analysis.problems.retain(|p| {
            !(p.kind == ProblemKind::Isolated
                && p.elements.iter().all(|e| {
                    sketch
                        .element(*e)
                        .is_some_and(|e| matches!(e.curve, SketchEntity::Point { .. }))
                }))
        });
    }
    Some(analysis)
}

/// Do projected (or intersected) elements of the profile close a loop that
/// holds another one? Then a Pad or Pocket takes the ring between them, as is
/// usual: the dialogs say so, since what was meant is often only the inner
/// loop, with the projection as construction.
pub fn projected_loops(sketch: &Sketch, analysis: &Analysis) -> bool {
    let closed = || analysis.profiles.iter().filter(|p| p.closed);
    closed().any(|p| p.depth > 0)
        && closed().any(|p| p.elements.iter().any(|e| sketch.is_linked(*e)))
}

/// Analyses the standard elements of `sketch` as stored (the sketch being
/// edited is kept solved, so coincident ends have equal coordinates).
pub fn analyse(sketch: &Sketch) -> Analysis {
    let tol = SKETCH_TOL;
    let all = sketch.profile_elements();
    let mut out = Analysis::default();

    // Elements that can be edges, and the ones that cannot.
    let mut active: Vec<Active> = Vec::new();
    for e in &all {
        if degenerate(&e.curve) {
            let at = e.points().first().map_or(DVec2::ZERO, |p| p.1);
            out.problems.push(Problem {
                kind: ProblemKind::Degenerate,
                elements: vec![e.id],
                points: Vec::new(),
                at,
            });
        } else if let Curve2::Point { p } = e.curve {
            out.problems.push(Problem {
                kind: ProblemKind::Isolated,
                elements: vec![e.id],
                points: vec![(Some(Ref::start(e.id)), p)],
                at: p,
            });
        } else {
            active.push(Active {
                id: e.id,
                curve: e.curve.clone(),
            });
        }
    }

    // Ends and the clusters of ends within the joining tolerance.
    let mut end_list: Vec<End> = Vec::new();
    for (i, a) in active.iter().enumerate() {
        if let Some([p, q]) = ends(&a.curve) {
            end_list.push(End {
                element: i,
                at: Ref::start(a.id),
                p,
                cluster: 0,
            });
            end_list.push(End {
                element: i,
                at: Ref::end(a.id),
                p: q,
                cluster: 0,
            });
        }
    }
    let mut parent: Vec<usize> = (0..end_list.len()).collect();
    for i in 0..end_list.len() {
        for j in 0..i {
            if end_list[i].p.distance(end_list[j].p) <= tol {
                union(&mut parent, i, j);
            }
        }
    }
    for (i, e) in end_list.iter_mut().enumerate() {
        e.cluster = find(&mut parent, i);
    }
    let cluster_size = |c: usize| end_list.iter().filter(|e| e.cluster == c).count();
    let free = |e: &End| cluster_size(e.cluster) == 1;
    out.open_ends = end_list.iter().filter(|e| free(e)).count();

    // Closed profiles: exactly the loops Pad builds.
    let curves: Vec<Curve2> = all.iter().map(|e| e.curve.clone()).collect();
    let loops = profile::find_loops(&curves, tol);
    let depths = profile::depths(&loops);
    let mut profile_of: Vec<Option<usize>> = vec![None; active.len()];
    for (k, l) in loops.iter().enumerate() {
        let mut elements: Vec<ElementId> = Vec::new();
        for &src in &l.src {
            let id = all[src].id;
            if !elements.contains(&id) {
                elements.push(id);
            }
            if let Some(i) = active.iter().position(|a| a.id == id) {
                profile_of[i].get_or_insert(k);
            }
        }
        out.profiles.push(Profile {
            elements,
            closed: true,
            open_ends: Vec::new(),
            depth: depths[k],
        });
    }

    // What is left over forms open chains.
    let left: Vec<usize> = (0..active.len())
        .filter(|&i| profile_of[i].is_none())
        .collect();
    let mut chain: Vec<usize> = (0..active.len()).collect();
    for a in &end_list {
        for b in &end_list {
            if a.cluster == b.cluster
                && profile_of[a.element].is_none()
                && profile_of[b.element].is_none()
            {
                union(&mut chain, a.element, b.element);
            }
        }
    }
    let mut roots: Vec<usize> = left.iter().map(|&i| find(&mut chain, i)).collect();
    roots.sort_unstable();
    roots.dedup();
    for root in roots {
        let members: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&i| find(&mut chain, i) == root)
            .collect();
        let index = out.profiles.len();
        for &i in &members {
            profile_of[i] = Some(index);
        }
        let elements = sorted(members.iter().map(|&i| active[i].id).collect());
        let open_ends: Vec<(Ref, DVec2)> = end_list
            .iter()
            .filter(|e| members.contains(&e.element) && free(e))
            .map(|e| (e.at, e.p))
            .collect();
        if let (true, [(ra, pa), (rb, pb)]) = (members.len() == 1, &open_ends[..]) {
            out.problems.push(Problem {
                kind: ProblemKind::Isolated,
                elements: elements.clone(),
                points: vec![(Some(*ra), *pa), (Some(*rb), *pb)],
                at: mid(*pa, *pb),
            });
        } else if !open_ends.is_empty() {
            let at = open_ends.iter().map(|e| e.1).sum::<DVec2>() / open_ends.len() as f64;
            out.problems.push(Problem {
                kind: ProblemKind::OpenProfile,
                elements: elements.clone(),
                points: open_ends.iter().map(|e| (Some(e.0), e.1)).collect(),
                at,
            });
        }
        out.profiles.push(Profile {
            elements,
            closed: false,
            open_ends,
            depth: 0,
        });
    }

    // Branching: three or more ends at one point.
    let mut seen: Vec<usize> = Vec::new();
    for e in &end_list {
        if seen.contains(&e.cluster) || cluster_size(e.cluster) < 3 {
            continue;
        }
        seen.push(e.cluster);
        let group: Vec<&End> = end_list.iter().filter(|x| x.cluster == e.cluster).collect();
        out.problems.push(Problem {
            kind: ProblemKind::Branching,
            elements: sorted(group.iter().map(|x| active[x.element].id).collect()),
            points: group.iter().map(|x| (Some(x.at), x.p)).collect(),
            at: e.p,
        });
    }

    // T-junctions: an end on the inside of another element.
    for e in &end_list {
        for (j, other) in active.iter().enumerate() {
            if j == e.element || geom2::distance(&other.curve, e.p) > tol {
                continue;
            }
            let at_its_end =
                ends(&other.curve).is_some_and(|q| q.iter().any(|x| x.distance(e.p) <= tol));
            if !at_its_end {
                out.problems.push(Problem {
                    kind: ProblemKind::TJunction,
                    elements: vec![active[e.element].id, other.id],
                    points: vec![(Some(e.at), e.p)],
                    at: e.p,
                });
            }
        }
    }

    // Pairs: crossings, overlaps.
    for i in 0..active.len() {
        for j in i + 1..active.len() {
            let (a, b) = (&active[i], &active[j]);
            let near_end = |p: DVec2| {
                [a, b]
                    .iter()
                    .any(|x| ends(&x.curve).is_some_and(|q| q.iter().any(|e| e.distance(p) <= tol)))
            };
            for p in geom2::intersections(&a.curve, &b.curve) {
                if near_end(p) {
                    continue;
                }
                let same = profile_of[i].is_some() && profile_of[i] == profile_of[j];
                out.problems.push(Problem {
                    kind: if same {
                        ProblemKind::SelfIntersection
                    } else {
                        ProblemKind::CrossingProfiles
                    },
                    elements: sorted(vec![a.id, b.id]),
                    points: vec![(None, p)],
                    at: p,
                });
            }
            if let Some(at) = overlap(&a.curve, &b.curve) {
                out.problems.push(Problem {
                    kind: ProblemKind::Overlap,
                    elements: sorted(vec![a.id, b.id]),
                    points: vec![(None, at)],
                    at,
                });
            }
        }
    }

    // Near gaps: ends of different elements, close but not joined.
    for (i, a) in end_list.iter().enumerate() {
        for b in &end_list[i + 1..] {
            let d = a.p.distance(b.p);
            if a.element != b.element && a.cluster != b.cluster && d > tol && d <= GAP_TOL {
                out.problems.push(Problem {
                    kind: ProblemKind::NearGap,
                    elements: sorted(vec![active[a.element].id, active[b.element].id]),
                    points: vec![(Some(a.at), a.p), (Some(b.at), b.p)],
                    at: mid(a.p, b.p),
                });
            }
        }
    }
    out
}

/// Why a sketch cannot be a profile because one of its profiles crosses itself
/// (an offset turned inside out, a bow tie): its two elements and the point,
/// `The profile crosses itself (element 3; element 7 at 12.5, 4)`. Pad, Pocket,
/// Shaft, Groove, Rib and Multi-sections give it instead of an invalid solid or
/// "no closed profile".
pub fn crossing(sketch: &Sketch) -> Option<crate::body::Failure> {
    use crate::body::{Detail, Failure, Word};
    let analysis = analyse(sketch);
    let p = analysis.crossing()?;
    let mut words = Vec::new();
    for e in &p.elements {
        if !words.is_empty() {
            words.push(Word::Sep("; "));
        }
        words.push(Word::Element(e.0));
    }
    words.push(Word::Raw(format!(
        " at {}, {}",
        round(p.at.x),
        round(p.at.y)
    )));
    Some(Failure {
        key: "err_profile_crosses",
        detail: Some(Detail(words)),
    })
}

/// A coordinate as a message shows it: up to three decimals, no trailing
/// zeros.
fn round(x: f64) -> String {
    let s = format!("{:.3}", x + 0.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// "Close": a line between the two open ends of an open profile, or a
/// coincidence joining the two ends of a near gap. The new constraints are
/// not solved here. Returns whether anything was added.
pub fn close(sketch: &mut Sketch, problem: &Problem) -> bool {
    use crate::constrain::on_current_branch;
    use crate::sketch::ConstraintKind;
    if !problem.can_close() {
        return false;
    }
    let (Some(ra), Some(rb)) = (problem.points[0].0, problem.points[1].0) else {
        return false;
    };
    let (pa, pb) = (problem.points[0].1, problem.points[1].1);
    match problem.kind {
        ProblemKind::OpenProfile => {
            let line = sketch.add(SketchEntity::Line { a: pa, b: pb });
            for (end, to) in [(Ref::start(line), ra), (Ref::end(line), rb)] {
                let kind = on_current_branch(sketch, ConstraintKind::Coincident { a: end, b: to });
                sketch.constrain(kind);
            }
        }
        _ => {
            let kind = on_current_branch(sketch, ConstraintKind::Coincident { a: ra, b: rb });
            sketch.constrain(kind);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::{ElementRole, Support};

    fn sketch() -> Sketch {
        Sketch::new(Support::Plane(FeatureId(1)))
    }

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn line(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> ElementId {
        s.add(SketchEntity::Line {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
        })
    }

    fn square(s: &mut Sketch, x: f64, y: f64, size: f64) -> Vec<ElementId> {
        let c = [(x, y), (x + size, y), (x + size, y + size), (x, y + size)];
        (0..4).map(|i| line(s, c[i], c[(i + 1) % 4])).collect()
    }

    fn kinds(a: &Analysis) -> Vec<ProblemKind> {
        a.problems.iter().map(|p| p.kind).collect()
    }

    #[test]
    fn an_empty_sketch_has_nothing_to_report() {
        let a = analyse(&sketch());
        assert_eq!(a, Analysis::default());
        assert!(!a.usable());
    }

    #[test]
    fn a_square_is_one_closed_profile_and_no_problem() {
        let mut s = sketch();
        let ids = square(&mut s, 0.0, 0.0, 10.0);
        let a = analyse(&s);
        assert!(a.problems.is_empty(), "{:?}", a.problems);
        assert_eq!(a.profiles.len(), 1);
        assert!(a.profiles[0].closed && a.profiles[0].depth == 0);
        assert_eq!(sorted(a.profiles[0].elements.clone()), ids);
        assert!(a.usable());
        assert_eq!(a.open_ends, 0);
    }

    #[test]
    fn nested_profiles_are_valid_and_report_their_depth() {
        let mut s = sketch();
        square(&mut s, 0.0, 0.0, 40.0);
        s.add(SketchEntity::Circle {
            center: v(20.0, 20.0),
            radius: 10.0,
        });
        square(&mut s, 18.0, 18.0, 4.0);
        let a = analyse(&s);
        assert!(a.problems.is_empty(), "{:?}", a.problems);
        let mut depths: Vec<usize> = a.profiles.iter().map(|p| p.depth).collect();
        depths.sort();
        assert_eq!(depths, vec![0, 1, 2]);
    }

    #[test]
    fn an_open_chain_lists_its_two_open_ends() {
        let mut s = sketch();
        let l = [
            line(&mut s, (0.0, 0.0), (10.0, 0.0)),
            line(&mut s, (10.0, 0.0), (10.0, 10.0)),
            line(&mut s, (10.0, 10.0), (0.0, 12.0)),
        ];
        let a = analyse(&s);
        assert_eq!(kinds(&a), vec![ProblemKind::OpenProfile]);
        let p = &a.problems[0];
        assert_eq!(p.elements, l.to_vec());
        assert_eq!(p.points.len(), 2);
        assert!(p.points.iter().any(|q| q.1 == v(0.0, 0.0)));
        assert!(p.points.iter().any(|q| q.1 == v(0.0, 12.0)));
        assert!(p.can_close());
        assert!(!a.usable());
        assert_eq!(a.open_ends, 2);
        assert!(!a.profiles[0].closed && a.profiles[0].open_ends.len() == 2);
    }

    #[test]
    fn a_lone_line_arc_or_point_is_isolated() {
        let mut s = sketch();
        let l = line(&mut s, (0.0, 0.0), (5.0, 0.0));
        let arc = s.add(SketchEntity::Arc {
            center: v(20.0, 0.0),
            start: v(25.0, 0.0),
            end: v(20.0, 5.0),
        });
        let point = s.add(SketchEntity::Point { p: v(50.0, 50.0) });
        let a = analyse(&s);
        let isolated: Vec<_> = a
            .problems
            .iter()
            .filter(|p| p.kind == ProblemKind::Isolated)
            .collect();
        assert_eq!(isolated.len(), 3);
        let mut ids: Vec<ElementId> = isolated.iter().map(|p| p.elements[0]).collect();
        ids.sort();
        assert_eq!(ids, vec![l, arc, point]);
        assert!(isolated.iter().all(|p| !p.can_close()));
        // A standard point never breaks Pad (find_loops skips it) but is
        // reported all the same.
        let mut t = sketch();
        square(&mut t, 0.0, 0.0, 10.0);
        t.add(SketchEntity::Point { p: v(50.0, 50.0) });
        let a = analyse(&t);
        assert_eq!(kinds(&a), vec![ProblemKind::Isolated]);
        assert!(a.usable());
    }

    #[test]
    fn construction_and_axis_are_ignored() {
        let mut s = sketch();
        square(&mut s, 0.0, 0.0, 10.0);
        let c = line(&mut s, (30.0, 0.0), (35.0, 0.0));
        s.set_role(c, ElementRole::Construction);
        let ax = line(&mut s, (50.0, 0.0), (60.0, 0.0));
        s.set_role(ax, ElementRole::Axis);
        let p = s.add(SketchEntity::Point { p: v(80.0, 0.0) });
        s.set_role(p, ElementRole::Construction);
        let a = analyse(&s);
        assert!(a.problems.is_empty(), "{:?}", a.problems);
        assert_eq!(a.profiles.len(), 1);
    }

    #[test]
    fn three_ends_at_one_point_branch() {
        let mut s = sketch();
        square(&mut s, 0.0, 0.0, 10.0);
        let spur = line(&mut s, (0.0, 0.0), (-6.0, -6.0));
        let a = analyse(&s);
        let b = a
            .problems
            .iter()
            .find(|p| p.kind == ProblemKind::Branching)
            .expect("a branching point");
        assert!(b.elements.contains(&spur) && b.elements.len() == 3);
        assert_eq!(b.at, v(0.0, 0.0));
        // The square is still a closed profile; the spur is open.
        assert!(a.usable());
        assert!(
            kinds(&a).contains(&ProblemKind::Isolated)
                || kinds(&a).contains(&ProblemKind::OpenProfile)
        );
    }

    #[test]
    fn an_end_on_the_inside_of_another_element_is_a_t_junction() {
        let mut s = sketch();
        let ids = square(&mut s, 0.0, 0.0, 10.0);
        let stem = line(&mut s, (5.0, 0.0), (5.0, -8.0));
        let a = analyse(&s);
        let t = a
            .problems
            .iter()
            .find(|p| p.kind == ProblemKind::TJunction)
            .expect("a T-junction");
        assert_eq!(t.elements, vec![stem, ids[0]]);
        assert_eq!(t.at, v(5.0, 0.0));
        assert_eq!(t.targets(), vec![stem]);
        // A line from a corner to the middle of the opposite side forms two
        // closed profiles in no way: it is a T-junction as well.
        assert!(a.problems.iter().all(|p| p.kind != ProblemKind::Overlap));
    }

    #[test]
    fn crossing_elements_are_self_intersection_or_crossing_profiles() {
        // A bow tie crosses itself.
        let mut s = sketch();
        line(&mut s, (0.0, 0.0), (10.0, 10.0));
        line(&mut s, (10.0, 10.0), (10.0, 0.0));
        line(&mut s, (10.0, 0.0), (0.0, 10.0));
        line(&mut s, (0.0, 10.0), (0.0, 0.0));
        let a = analyse(&s);
        let x = a
            .problems
            .iter()
            .find(|p| p.kind == ProblemKind::SelfIntersection)
            .expect("the bow tie crosses itself");
        assert!(x.at.distance(v(5.0, 5.0)) < 1e-9);

        // Two squares that overlap partly cross as profiles.
        let mut s = sketch();
        square(&mut s, 0.0, 0.0, 10.0);
        square(&mut s, 5.0, 5.0, 10.0);
        let a = analyse(&s);
        assert_eq!(a.count(ProblemKind::CrossingProfiles), 2);
        assert_eq!(a.count(ProblemKind::SelfIntersection), 0);

        // A circle through a square.
        let mut s = sketch();
        square(&mut s, 0.0, 0.0, 10.0);
        s.add(SketchEntity::Circle {
            center: v(10.0, 5.0),
            radius: 3.0,
        });
        assert_eq!(analyse(&s).count(ProblemKind::CrossingProfiles), 2);
    }

    #[test]
    fn duplicates_and_overlaps_are_found_on_every_kind_of_carrier() {
        let mut s = sketch();
        square(&mut s, 0.0, 0.0, 10.0);
        let dup = line(&mut s, (0.0, 0.0), (10.0, 0.0));
        let a = analyse(&s);
        let o = a
            .problems
            .iter()
            .find(|p| p.kind == ProblemKind::Overlap)
            .expect("a duplicate line");
        assert_eq!(o.targets(), vec![dup]);

        // Collinear, overlapping over part of the length; touching ends only
        // does not count.
        let mut s = sketch();
        line(&mut s, (0.0, 0.0), (10.0, 0.0));
        line(&mut s, (6.0, 0.0), (16.0, 0.0));
        line(&mut s, (30.0, 0.0), (40.0, 0.0));
        line(&mut s, (40.0, 0.0), (50.0, 0.0));
        let a = analyse(&s);
        assert_eq!(a.count(ProblemKind::Overlap), 1);

        // Arcs and circles on one circle.
        let mut s = sketch();
        let c = v(0.0, 0.0);
        s.add(SketchEntity::Circle {
            center: c,
            radius: 5.0,
        });
        s.add(SketchEntity::Arc {
            center: c,
            start: v(5.0, 0.0),
            end: v(0.0, 5.0),
        });
        let a = analyse(&s);
        assert_eq!(a.count(ProblemKind::Overlap), 1);
        // Two arcs that only meet at their ends do not overlap.
        let mut s = sketch();
        s.add(SketchEntity::Arc {
            center: c,
            start: v(5.0, 0.0),
            end: v(0.0, 5.0),
        });
        s.add(SketchEntity::Arc {
            center: c,
            start: v(0.0, 5.0),
            end: v(-5.0, 0.0),
        });
        assert_eq!(analyse(&s).count(ProblemKind::Overlap), 0);
        // Concentric circles of different radii do not either.
        let mut s = sketch();
        for r in [5.0, 6.0] {
            s.add(SketchEntity::Circle {
                center: c,
                radius: r,
            });
        }
        assert!(analyse(&s).problems.is_empty());
    }

    #[test]
    fn ends_closer_than_the_gap_tolerance_but_not_joined_are_a_near_gap() {
        let mut s = sketch();
        let ids = square(&mut s, 0.0, 0.0, 10.0);
        // Move the end of the last side 0.005 mm off the corner.
        if let Some(e) = s.elements.iter_mut().find(|e| e.id == ids[3]) {
            e.curve = SketchEntity::Line {
                a: v(0.0, 10.0),
                b: v(0.0, 0.005),
            };
        }
        let a = analyse(&s);
        let gap = a
            .problems
            .iter()
            .find(|p| p.kind == ProblemKind::NearGap)
            .expect("a near gap");
        assert!(gap.can_close());
        assert!(!a.usable(), "the profile is not closed at 1e-6");
        // A gap above the tolerance is only an open profile.
        let mut t = sketch();
        let ids = square(&mut t, 0.0, 0.0, 10.0);
        if let Some(e) = t.elements.iter_mut().find(|e| e.id == ids[3]) {
            e.curve = SketchEntity::Line {
                a: v(0.0, 10.0),
                b: v(0.0, 0.5),
            };
        }
        let a = analyse(&t);
        assert_eq!(a.count(ProblemKind::NearGap), 0);
        assert_eq!(a.count(ProblemKind::OpenProfile), 1);
    }

    #[test]
    fn collapsed_elements_are_degenerate_and_do_not_join_anything() {
        let mut s = sketch();
        let zero = line(&mut s, (3.0, 3.0), (3.0, 3.0));
        let circle = s.add(SketchEntity::Circle {
            center: v(9.0, 9.0),
            radius: 0.0,
        });
        let a = analyse(&s);
        assert_eq!(a.count(ProblemKind::Degenerate), 2);
        let mut ids: Vec<_> = a.problems.iter().map(|p| p.elements[0]).collect();
        ids.sort();
        assert_eq!(ids, vec![zero, circle]);
        assert!(a.profiles.is_empty());
    }

    #[test]
    fn closing_an_open_profile_or_a_gap_makes_it_usable() {
        let mut s = sketch();
        line(&mut s, (0.0, 0.0), (10.0, 0.0));
        line(&mut s, (10.0, 0.0), (10.0, 10.0));
        line(&mut s, (10.0, 10.0), (0.0, 10.0));
        let a = analyse(&s);
        assert!(close(&mut s, &a.problems[0]));
        crate::constrain::solve(&mut s, &[]);
        let a = analyse(&s);
        assert!(a.problems.is_empty(), "{:?}", a.problems);
        assert!(a.usable());
    }
}
