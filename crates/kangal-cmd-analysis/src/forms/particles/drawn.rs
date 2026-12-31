// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures of particles: the walls and a small solid for every ball or
//! parcel, moved from moment to moment. What a grain has no wall has, and
//! the other way round: such places are not numbers, and a picture leaves
//! them out.

use super::scene::Scene;
use super::{M, PA};
use crate::analysis::{FieldForm, FieldValues, ItemId, SolvedBody};
use crate::analysis_fields::{Fields, Skin, Step};
use glam::{DQuat, DVec3};
use kangal_particles::{Motion, Scores, Wall};
use std::collections::HashMap;
use std::sync::Arc;

/// So many places over all moments together are kept at most: 240 MB.
const MOST_PLACES: usize = 2_000_000;
/// But so many moments at least.
const LEAST_MOMENTS: usize = 12;
/// So many triangles a picture has at most.
const MOST_TRIANGLES: usize = 600_000;

/// A particle in a picture; lengths in m.
#[derive(Clone, Copy)]
pub(in crate::forms) struct Seen<const N: usize> {
    pub id: u32,
    pub at: DVec3,
    pub turn: DQuat,
    /// The number of its shape, and how many times as large it is.
    pub shape: usize,
    pub size: f64,
    /// In the units of the document.
    pub values: [f64; N],
}

/// A ball of a shape: where from its middle, and the radius, m.
pub(in crate::forms) type Ball = (DVec3, f64);

/// What a shape looks like about its middle, m.
pub(in crate::forms) enum Look {
    Balls(Vec<Ball>),
    /// Its corners and triangles.
    Skin(Vec<DVec3>, Vec<[u32; 3]>),
}

impl Look {
    /// So many balls it takes to draw it; a skin is about one.
    fn balls(&self) -> usize {
        match self {
            Look::Balls(all) => all.len(),
            Look::Skin(..) => 1,
        }
    }

    /// Its points and triangles, with `solid` for a ball.
    fn drawn(&self, solid: &Solid) -> (Vec<DVec3>, Vec<[u32; 3]>) {
        let balls = match self {
            Look::Balls(all) => all,
            Look::Skin(points, triangles) => return (points.clone(), triangles.clone()),
        };
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        for (at, radius) in balls {
            let shift = points.len() as u32;
            points.extend(solid.points.iter().map(|p| *at + *p * *radius));
            triangles.extend(solid.triangles.iter().map(|t| t.map(|n| n + shift)));
        }
        (points, triangles)
    }
}

/// A moment that is drawn.
#[derive(Clone, Copy)]
pub(in crate::forms) struct Moment<'a> {
    /// s.
    pub time: f64,
    /// By wall: how far one that swings is turned, rad; empty when none does.
    pub turned: &'a [f64],
}

/// What stands for a ball: points at about its radius, triangles outwards.
struct Solid {
    points: Vec<DVec3>,
    triangles: &'static [[u32; 3]],
}

const FOUR: [[u32; 3]; 4] = [[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]];
const EIGHT: [[u32; 3]; 8] = [
    [0, 2, 4],
    [2, 1, 4],
    [1, 3, 4],
    [3, 0, 4],
    [2, 0, 5],
    [1, 2, 5],
    [3, 1, 5],
    [0, 3, 5],
];
const TWENTY: [[u32; 3]; 20] = [
    [0, 11, 5],
    [0, 5, 1],
    [0, 1, 7],
    [0, 7, 10],
    [0, 10, 11],
    [1, 5, 9],
    [5, 11, 4],
    [11, 10, 2],
    [10, 7, 6],
    [7, 1, 8],
    [3, 9, 4],
    [3, 4, 2],
    [3, 2, 6],
    [3, 6, 8],
    [3, 8, 9],
    [4, 9, 5],
    [2, 4, 11],
    [6, 2, 10],
    [8, 6, 7],
    [9, 8, 1],
];

impl Solid {
    /// Its corners reach as far beyond the ball as its sides stay inside.
    fn new(raw: &[[f64; 3]], triangles: &'static [[u32; 3]], reach: f64) -> Solid {
        let point = |p: &[f64; 3]| DVec3::from(*p).normalize() * reach;
        Solid {
            points: raw.iter().map(point).collect(),
            triangles,
        }
    }

    /// The finest that is not too much for `balls` of them.
    fn of(balls: usize) -> Solid {
        const G: f64 = 1.618_033_988_749_895;
        let most = MOST_TRIANGLES / balls.max(1);
        let places = MOST_PLACES / LEAST_MOMENTS / balls.max(1);
        if most >= TWENTY.len() && places >= 12 {
            let raw = [
                [-1.0, G, 0.0],
                [1.0, G, 0.0],
                [-1.0, -G, 0.0],
                [1.0, -G, 0.0],
                [0.0, -1.0, G],
                [0.0, 1.0, G],
                [0.0, -1.0, -G],
                [0.0, 1.0, -G],
                [G, 0.0, -1.0],
                [G, 0.0, 1.0],
                [-G, 0.0, -1.0],
                [-G, 0.0, 1.0],
            ];
            return Solid::new(&raw, &TWENTY, 1.11);
        }
        if most >= EIGHT.len() && places >= 6 {
            let raw = [
                [1.0, 0.0, 0.0],
                [-1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, -1.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, -1.0],
            ];
            return Solid::new(&raw, &EIGHT, 1.27);
        }
        let raw = [
            [1.0, 1.0, 1.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, 1.0, -1.0],
        ];
        Solid::new(&raw, &FOUR, 1.5)
    }
}

/// Values on the walls that stay the same over the time, by place.
pub(in crate::forms) struct OnWalls {
    form: &'static FieldForm,
    sizes: Vec<f64>,
    along: Vec<DVec3>,
}

/// Which bodies the nodes and triangles of the skin belong to.
pub(in crate::forms) struct Drawn {
    pub fields: Fields,
    pub bodies: Vec<SolvedBody>,
    pub notes: Vec<String>,
}

/// The nodes of the walls, one wall after the other.
fn nodes(walls: &[Wall]) -> usize {
    walls.iter().map(|w| w.points.len()).sum()
}

/// By node of the walls: the push there by area, MPa. The pushes of the
/// triangles are shared among their corners, so that adding up over the
/// triangles gives the whole push again.
pub(in crate::forms) fn pushes(
    form: &'static FieldForm,
    walls: &[Wall],
    scores: &[Scores],
) -> OnWalls {
    let mut along = Vec::with_capacity(nodes(walls));
    for (wall, s) in walls.iter().zip(scores) {
        let mut own = vec![(DVec3::ZERO, 0.0); wall.points.len()];
        for (t, score) in wall.triangles.iter().zip(&s.triangles) {
            let [a, b, c] = t.map(|n| wall.points[n as usize]);
            let area = 0.5 * (b - a).cross(c - a).length();
            for n in t {
                own[*n as usize].0 += score.force;
                own[*n as usize].1 += area;
            }
        }
        let by_area = |(force, area): (DVec3, f64)| match area > 0.0 {
            true => force / area / PA,
            false => DVec3::ZERO,
        };
        along.extend(own.into_iter().map(by_area));
    }
    OnWalls {
        form,
        sizes: along.iter().map(|v| v.length()).collect(),
        along,
    }
}

/// By node of the walls: the depth worn off, mm, when `worn` (wall, triangle)
/// is that of the triangles, m.
pub(in crate::forms) fn wear(
    form: &'static FieldForm,
    walls: &[Wall],
    worn: &dyn Fn(usize, usize) -> f64,
) -> OnWalls {
    let mut sizes = Vec::with_capacity(nodes(walls));
    for (w, wall) in walls.iter().enumerate() {
        let mut own = vec![[0.0; 2]; wall.points.len()];
        for (i, t) in wall.triangles.iter().enumerate() {
            let [a, b, c] = t.map(|n| wall.points[n as usize]);
            let area = 0.5 * (b - a).cross(c - a).length();
            for n in t {
                own[*n as usize][0] += worn(w, i) * area;
                own[*n as usize][1] += area;
            }
        }
        let mean = |[sum, area]: [f64; 2]| if area > 0.0 { sum / area / M } else { 0.0 };
        sizes.extend(own.into_iter().map(mean));
    }
    OnWalls {
        form,
        sizes,
        along: Vec::new(),
    }
}

impl OnWalls {
    /// The largest value.
    pub(in crate::forms) fn most(&self) -> f64 {
        self.sizes.iter().copied().fold(0.0, kangal_field::larger)
    }

    /// The largest value of every wall.
    pub(in crate::forms) fn by_wall(&self, walls: &[Wall]) -> Vec<f64> {
        let mut left = &self.sizes[..];
        let mut of = |w: &Wall| {
            let (own, rest) = left.split_at(w.points.len().min(left.len()));
            left = rest;
            own.iter().copied().fold(0.0, kangal_field::larger)
        };
        walls.iter().map(&mut of).collect()
    }

    /// Over all `count` nodes; those behind the walls have none.
    fn values(&self, count: usize) -> FieldValues {
        let mut sizes = self.sizes.clone();
        sizes.resize(count, f64::NAN);
        let mut along = self.along.clone();
        if !along.is_empty() {
            along.resize(count, DVec3::NAN);
        }
        FieldValues {
            sizes,
            along,
            ..FieldValues::plain(self.form, Vec::new())
        }
    }
}

/// A particle that is drawn.
struct Slot {
    shape: usize,
    /// Its first node.
    node: usize,
    /// Where it is, or was last.
    last: DVec3,
}

/// Which of `moments` are drawn when each has `nodes` places.
fn shown(moments: usize, nodes: usize) -> Vec<usize> {
    let most = (MOST_PLACES / nodes.max(1)).max(LEAST_MOMENTS);
    if moments <= most {
        return (0..moments).collect();
    }
    let last = moments - 1;
    (0..most)
        .map(|k| (k * last + (most - 1) / 2) / (most - 1))
        .collect()
}

/// The pictures. `seen(k)` gives the particles at moment `moments[k]`, `forms`
/// are what their values mean, `on_walls` the values of the walls. `bodies` are
/// the items of the bodies the walls come from.
pub(in crate::forms) fn drawn<const N: usize>(
    scene: &Scene,
    bodies: &[Option<ItemId>],
    shapes: &[Look],
    moments: &[Moment],
    seen: &dyn Fn(usize) -> Vec<Seen<N>>,
    forms: [&'static FieldForm; N],
    on_walls: &[OnWalls],
) -> Drawn {
    let mut notes = Vec::new();
    // Every particle with where it was first.
    let mut first: Vec<Seen<N>> = Vec::new();
    let mut slot_of: HashMap<u32, usize> = HashMap::new();
    for k in 0..moments.len() {
        for s in seen(k) {
            slot_of.entry(s.id).or_insert_with(|| {
                first.push(s);
                first.len() - 1
            });
        }
    }
    let count = |all: &[Seen<N>]| all.iter().map(|s| shapes[s.shape].balls()).sum::<usize>();
    // Too many to draw: every second, third, ... of them.
    let every = (count(&first) * FOUR.len()).div_ceil(MOST_TRIANGLES).max(1);
    if every > 1 {
        first = first.into_iter().step_by(every).collect();
        slot_of = first.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        notes.push(format!("the pictures show one of {every} particles"));
    }
    let solid = Solid::of(count(&first));
    let looks: Vec<_> = shapes.iter().map(|s| s.drawn(&solid)).collect();

    let mut skin = Skin::default();
    let mut own_bodies: Vec<SolvedBody> = Vec::new();
    for (wall, origin) in scene.walls.iter().zip(&scene.origins) {
        let start = [skin.nodes.len(), skin.triangles.len()];
        let shift = start[0] as u32;
        skin.nodes.extend(wall.points.iter().map(|p| *p / M));
        skin.triangles
            .extend(wall.triangles.iter().map(|t| t.map(|n| n + shift)));
        skin.faces.extend(&origin.faces);
        let ends = [skin.nodes.len(), skin.triangles.len()];
        let Some(body) = bodies[origin.body] else {
            continue;
        };
        // A belt stands behind the rest of its body.
        match own_bodies.last_mut().filter(|b| b.body == body) {
            Some(b) => (b.nodes[1], b.skin[1]) = (ends[0], ends[1]),
            None => own_bodies.push(SolvedBody {
                body,
                nodes: [start[0], ends[0]],
                skin: [start[1], ends[1]],
            }),
        }
    }
    let of_walls = skin.nodes.len();
    let mut slots: Vec<Slot> = Vec::with_capacity(first.len());
    for s in &first {
        slots.push(Slot {
            shape: s.shape,
            node: skin.nodes.len(),
            last: s.at,
        });
        let (points, triangles) = &looks[s.shape];
        let shift = skin.nodes.len() as u32;
        let place = |p: &DVec3| (s.at + s.turn * (*p * s.size)) / M;
        skin.nodes.extend(points.iter().map(place));
        let own = triangles.iter().map(|t| t.map(|n| n + shift));
        skin.triangles.extend(own);
    }
    // They lie on no face.
    skin.faces.resize(skin.triangles.len(), u32::MAX);

    let kept = shown(moments.len(), skin.nodes.len());
    if kept.len() < moments.len() {
        notes.push(format!(
            "the pictures show {} of {} moments: there are many particles",
            kept.len(),
            moments.len()
        ));
    }
    let all = skin.nodes.len();
    let mut steps = Vec::with_capacity(kept.len());
    for k in kept {
        let Moment { time, turned } = moments[k];
        let mut displacement: Vec<DVec3> = Vec::with_capacity(all);
        for (w, wall) in scene.walls.iter().enumerate() {
            let pose = match wall.motion {
                Motion::Swings(h) => h.pose(turned.get(w).copied().unwrap_or(0.0)),
                _ => wall.pose(time),
            };
            // One that is gone becomes a point.
            let nowhere = wall.points.first().copied().unwrap_or(DVec3::ZERO);
            let there = wall.is_there(time);
            let moved = |p: &DVec3| match there {
                true => (pose.out(*p) - *p) / M,
                false => (nowhere - *p) / M,
            };
            displacement.extend(wall.points.iter().map(moved));
        }
        let mut now: Vec<Option<Seen<N>>> = vec![None; slots.len()];
        for s in seen(k) {
            if let Some(i) = slot_of.get(&s.id) {
                now[*i] = Some(s);
            }
        }
        let mut values: [Vec<f64>; N] = std::array::from_fn(|_| {
            let mut own = Vec::with_capacity(all);
            own.resize(of_walls, f64::NAN);
            own
        });
        for (slot, now) in slots.iter_mut().zip(&now) {
            let mut node = slot.node;
            if let Some(s) = now {
                slot.last = s.at;
            }
            for p in &looks[slot.shape].0 {
                // One that is not there is a point where it was last.
                let at = now
                    .as_ref()
                    .map_or(slot.last, |s| s.at + s.turn * (*p * s.size));
                displacement.push(at / M - skin.nodes[node]);
                node += 1;
                for (v, own) in values.iter_mut().enumerate() {
                    own.push(now.as_ref().map_or(f64::NAN, |s| s.values[v]));
                }
            }
        }
        let own = values.into_iter().zip(forms);
        let mut fields: Vec<FieldValues> =
            own.map(|(v, form)| FieldValues::plain(form, v)).collect();
        fields.extend(on_walls.iter().map(|w| w.values(all)));
        steps.push(Step {
            at: time,
            displacement,
            forms: fields,
            ..Step::default()
        });
    }
    Drawn {
        fields: Fields {
            skin: Arc::new(skin),
            steps,
        },
        bodies: own_bodies,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::Origin;
    use super::*;
    use crate::analysis::{BULK_PUSH, GRAIN_SPEED};
    use kangal_particles::{Room, TriangleScore};

    /// Every solid is closed, turned outwards and about as large as a ball.
    #[test]
    fn what_stands_for_a_ball_is_about_as_large() {
        for balls in [10, 20_000, 100_000] {
            let s = Solid::of(balls);
            let volume = |t: &[u32; 3]| {
                let [a, b, c] = t.map(|n| s.points[n as usize]);
                a.dot(b.cross(c)) / 6.0
            };
            assert!(s.triangles.iter().all(|t| volume(t) > 0.0), "{balls}");
            let all: f64 = s.triangles.iter().map(volume).sum();
            let ball = 4.0 / 3.0 * std::f64::consts::PI;
            assert!((0.35..1.1).contains(&(all / ball)), "{balls}: {all}");
            let mut sides = std::collections::BTreeSet::new();
            for t in s.triangles {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    assert!(sides.insert((a, b)));
                }
            }
            assert!(sides.iter().all(|(a, b)| sides.contains(&(*b, *a))));
        }
    }

    fn plate() -> Wall {
        Wall {
            name: "plate".into(),
            points: vec![DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1.0, 1.0, 0.0)],
            triangles: vec![[0, 1, 2], [1, 3, 2]],
            ..Wall::default()
        }
    }

    /// The push by area on the nodes adds up to the forces of the triangles.
    #[test]
    fn a_push_is_kept_when_it_is_shared_among_the_nodes() {
        let score = |force| TriangleScore {
            force,
            ..TriangleScore::default()
        };
        let scores = Scores {
            triangles: vec![score(DVec3::Z * -3.0), score(DVec3::new(0.5, 0.0, -1.0))],
            ..Scores::default()
        };
        let wall = plate();
        let own = pushes(&BULK_PUSH, std::slice::from_ref(&wall), &[scores]);
        let mut sum = DVec3::ZERO;
        for t in &wall.triangles {
            let mean: DVec3 = t.iter().map(|n| own.along[*n as usize]).sum::<DVec3>() / 3.0;
            sum += mean * PA * 0.5;
        }
        assert!(sum.distance(DVec3::new(0.5, 0.0, -4.0)) < 1e-9, "{sum}");
    }

    /// A grain that comes later and leaves again: a point without a value
    /// before and after, a ball in between.
    #[test]
    fn a_grain_is_only_drawn_while_it_is_there() {
        let scene = Scene {
            walls: vec![plate()],
            origins: vec![Origin {
                body: 0,
                faces: vec![4, 4],
            }],
            gravity: DVec3::NEG_Z,
            outlets: Vec::new(),
            room: Room::EMPTY,
            notes: Vec::new(),
        };
        let bodies = [Some(7)];
        let seen = |k: usize| -> Vec<Seen<1>> {
            let one = Seen {
                id: 3,
                at: DVec3::new(0.5, 0.5, 0.1 * k as f64),
                turn: DQuat::IDENTITY,
                shape: 0,
                size: 1.0,
                values: [k as f64],
            };
            if k == 1 || k == 2 {
                vec![one]
            } else {
                Vec::new()
            }
        };
        let shapes = [Look::Balls(vec![(DVec3::ZERO, 0.05)])];
        let times = [0.0, 1.0, 2.0, 3.0].map(|time| Moment { time, turned: &[] });
        let d = drawn(&scene, &bodies, &shapes, &times, &seen, [&GRAIN_SPEED], &[]);
        assert_eq!((d.bodies[0].nodes, d.bodies[0].skin), ([0, 4], [0, 2]));
        let skin = &d.fields.skin;
        assert_eq!(skin.faces.len(), skin.triangles.len());
        let span = |k: usize| {
            let step = &d.fields.steps[k];
            let place = |n: usize| skin.nodes[n] + step.displacement[n];
            let all: Vec<DVec3> = (4..skin.nodes.len()).map(place).collect();
            let far = all
                .iter()
                .map(|p| p.distance(all[0]))
                .fold(0.0, kangal_field::larger);
            (far, all[0].z, step.forms[0].sizes[4])
        };
        let (far, z, speed) = span(0);
        assert!(far < 1e-9 && (z - 100.0).abs() < 1e-9 && speed.is_nan());
        let (far, _, speed) = span(2);
        assert!(far > 90.0 && speed == 2.0);
        let (far, z, speed) = span(3);
        assert!(far < 1e-9 && (z - 200.0).abs() < 1e-9 && speed.is_nan());
        assert!(d.fields.steps[1].forms[0].sizes[0].is_nan(), "a wall");
    }

    #[test]
    fn many_particles_leave_fewer_moments_with_both_ends() {
        assert_eq!(shown(5, 100), [0, 1, 2, 3, 4]);
        let few = shown(201, 10_000_000);
        assert_eq!(few.len(), LEAST_MOMENTS);
        assert_eq!((few[0], few[LEAST_MOMENTS - 1]), (0, 200));
    }
}
