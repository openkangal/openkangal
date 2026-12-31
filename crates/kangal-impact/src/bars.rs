// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars and ropes on their way: how their points turn, which of them are one, and
//! what those that end on a surface hand on. Design:
//! `docs/design/walls-in-a-blow.md`, "Bars and ropes".

use crate::bar::{Bar, BarSection};
use crate::bodies::{Bodies, State};
use crate::bond::Follower;
use crate::fixed::Plane;
use crate::rod::{Ends, Rod};
use crate::vec3::{add_to, cross, dot, length, sub, unit, V3};
use crate::walls::Told;
use crate::{Fields, ImpactError, MostStress, Study};
use glam::{DMat3, DQuat, DVec3};
use kangal_field::larger;
use kangal_sheet::Metal;

struct Line {
    section: BarSection,
    metal: Metal,
    /// Where its curve ends.
    end: Option<f64>,
    rope: bool,
    rods: Vec<Rod>,
}

/// A point that is one stiff piece with another one.
struct Member {
    node: usize,
    root: usize,
    /// From the root, as drawn.
    arm: V3,
}

/// A point of a bar that is fixed to a triangle and turns with it.
struct Rooted {
    node: usize,
    facet: [u32; 3],
}

pub(crate) struct Bars {
    lines: Vec<Line>,
    /// The number of the first among all bodies, and of its first node.
    first: usize,
    from: usize,
    members: Vec<Member>,
    rooted: Vec<Rooted>,
    /// Directions about which a point cannot turn, square to each other.
    still: Vec<(usize, Vec<V3>)>,
    /// What turns each point now.
    torque: Vec<V3>,
    /// By which length a turning at each point is made a way, for the step.
    reach: Vec<f64>,
}

const MEET: ImpactError = ImpactError::Input(
    "two points of bars that are one: the one that leads must not follow another point, and one \
     that goes along must be free",
);

fn at(bodies: &Bodies, state: &State, n: usize) -> DVec3 {
    DVec3::from_array(bodies.at(state, n))
}

/// Joins what meets: the leading points take the mass of the others and what that
/// adds to their own turning. To be done before anything follows a surface.
fn meet(study: &Study, bodies: &mut Bodies) -> Result<Vec<Member>, ImpactError> {
    let from = bodies
        .lines
        .first()
        .map_or(bodies.places.len(), |l| l.first);
    let mut out: Vec<Member> = Vec::with_capacity(study.meets.len());
    let mut leads = vec![false; bodies.places.len()];
    let mut goes = leads.clone();
    for m in &study.meets {
        let number = |n: &crate::NodeRef| {
            let (first, nodes) = bodies.span(n.body)?;
            let own = first + n.node as usize;
            ((n.node as usize) < nodes && own >= from).then_some(own)
        };
        let (Some(node), Some(root)) = (number(&m.node), number(&m.with)) else {
            return Err(MEET);
        };
        let is_rope = |n: usize| bodies.turning[n - from] == 0.0;
        if node == root || goes[node] || goes[root] || leads[node] {
            return Err(MEET);
        }
        if is_rope(root) && !is_rope(node) {
            return Err(ImpactError::Input(
                "a bar cannot be led by a rope: let the bar lead",
            ));
        }
        (goes[node], leads[root]) = (true, true);
        out.push(Member {
            node,
            root,
            arm: sub(bodies.places[node], bodies.places[root]),
        });
    }
    let held = |body: usize, node: u32| bodies.span(body).map(|s| s.0 + node as usize);
    let taken = (study.holds.iter().map(|h| (h.body, h.node)))
        .chain(study.follows.iter().map(|f| (f.node.body, f.node.node)));
    if taken.filter_map(|(b, n)| held(b, n)).any(|n| goes[n]) {
        return Err(MEET);
    }
    for m in &out {
        let mass = bodies.mass[m.node];
        bodies.inertia[m.root] += mass;
        bodies.inertia[m.node] = 0.0;
        let more = bodies.turning[m.node - from] + mass * dot(m.arm, m.arm);
        bodies.turning[m.node - from] = 0.0;
        if bodies.turning[m.root - from] > 0.0 {
            bodies.turning[m.root - from] += more;
        }
    }
    Ok(out)
}

/// What the bars bring before anything is bound.
pub(crate) struct Met(Vec<Member>);

impl Met {
    pub fn new(study: &Study, bodies: &mut Bodies) -> Result<Met, ImpactError> {
        meet(study, bodies).map(Met)
    }
}

impl Bars {
    pub fn new(
        study: &Study,
        bodies: &mut Bodies,
        Met(members): Met,
        followers: &[Follower],
    ) -> Result<Bars, ImpactError> {
        let nodes = bodies.places.len();
        let from = bodies.lines.first().map_or(nodes, |l| l.first);
        let mut out = Bars {
            lines: Vec::with_capacity(study.bars.len()),
            first: study.bodies.len() + study.walls.len(),
            from,
            members,
            rooted: Vec::new(),
            still: Vec::new(),
            torque: vec![[0.0; 3]; nodes - from],
            reach: vec![1.0; nodes - from],
        };
        for (bar, line) in study.bars.iter().zip(&bodies.lines) {
            out.add(bar, line.first)?;
        }
        for f in followers.iter().filter(|f| f.node as usize >= from) {
            let node = f.node as usize;
            if bodies.turning[node - from] > 0.0 {
                // Turned by the surface, its own small inertia is left out.
                bodies.turning[node - from] = 0.0;
                out.rooted.push(Rooted {
                    node,
                    facet: f.facet,
                });
            }
        }
        for (reach, (turning, mass)) in
            (out.reach.iter_mut()).zip(bodies.turning.iter().zip(&bodies.inertia[from..]))
        {
            if *turning > 0.0 && *mass > 0.0 {
                *reach = (turning / mass).sqrt();
            }
        }
        // One that goes along is asked at its root.
        let goes = |n: usize| out.members.iter().any(|m| m.node == n);
        if out.still.iter().any(|s| goes(s.0)) {
            return Err(MEET);
        }
        Ok(out)
    }

    fn add(&mut self, bar: &Bar, first: usize) -> Result<(), ImpactError> {
        let (metal, end) = bar.metal()?;
        let kind = (&metal, bar.rope);
        let pieces = bar.points.windows(2).zip(&bar.up).enumerate();
        let rods: Vec<Rod> = pieces
            .map(|(n, (ends, up))| {
                let at = [ends[0], ends[1]].map(DVec3::from_array);
                let nodes = [first + n, first + n + 1];
                Rod::new(nodes, at, DVec3::from_array(*up), &bar.section, kind)
            })
            .collect();
        for rod in &rods {
            for n in rod.nodes {
                self.reach[n - self.from] = rod.length / 12f64.sqrt();
            }
        }
        for (n, axis) in &bar.still {
            let node = first + *n as usize;
            let known = self.still.iter().position(|s| s.0 == node);
            let own = known.unwrap_or_else(|| {
                self.still.push((node, Vec::new()));
                self.still.len() - 1
            });
            let own = &mut self.still[own].1;
            let mut left = unit(*axis).unwrap_or([0.0; 3]);
            for d in own.iter() {
                let along = dot(left, *d);
                add_to(&mut left, *d, -along);
            }
            if length(left) > 1e-6 {
                own.extend(unit(left));
            }
        }
        self.lines.push(Line {
            section: bar.section.clone(),
            metal,
            end,
            rope: bar.rope,
            rods,
        });
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Adds the forces of all bars to `force`, and keeps what turns their points.
    pub fn take(&mut self, bodies: &Bodies, state: &State, time: f64, force: &mut [V3]) -> Told {
        let mut out = Told::default();
        self.torque.fill([0.0; 3]);
        for (b, line) in self.lines.iter_mut().enumerate() {
            let kind = (&line.metal, line.rope);
            for (e, rod) in line.rods.iter_mut().enumerate() {
                let ends = Ends {
                    at: rod.nodes.map(|n| at(bodies, state, n)),
                    turned: rod.nodes.map(|n| state.turned[n - self.from]),
                };
                let Some(own) = rod.pull(&ends, &line.section, kind, time) else {
                    out.crushed.get_or_insert([self.first + b, e]);
                    continue;
                };
                out.elastic += own.elastic;
                for (k, sign) in [(0, 1.0), (1, -1.0)] {
                    let n = rod.nodes[k];
                    add_to(&mut force[n], own.force.to_array(), sign);
                    let torque = own.torques[k].to_array();
                    add_to(&mut self.torque[n - self.from], torque, 1.0);
                }
            }
        }
        out
    }

    /// Gives what acts on points that go along to those that lead them. To be done
    /// before the points that lie on surfaces hand on their own.
    pub fn gather(&mut self, bodies: &Bodies, state: &State, force: &mut [V3]) {
        for m in &self.members {
            let own = std::mem::take(&mut force[m.node]);
            add_to(&mut force[m.root], own, 1.0);
            let arm = sub(bodies.at(state, m.node), bodies.at(state, m.root));
            let mut turns = std::mem::take(&mut self.torque[m.node - self.from]);
            add_to(&mut turns, cross(arm, own), 1.0);
            add_to(&mut self.torque[m.root - self.from], turns, 1.0);
        }
        for r in &self.rooted {
            let torque = std::mem::take(&mut self.torque[r.node - self.from]);
            let t = r.facet.map(|c| bodies.at(state, c as usize));
            let Some(plane) = Plane::of(t) else { continue };
            for (c, slope) in r.facet.iter().zip(plane.slopes) {
                let aside = cross(plane.normal, slope);
                let own = &mut force[*c as usize];
                add_to(own, plane.normal, -dot(aside, torque));
                add_to(own, aside, 0.5 * dot(torque, plane.normal));
            }
        }
    }

    /// Lets what turns the points act for `time`. A point that cannot turn about an
    /// axis does not begin to.
    pub fn kick(&self, bodies: &Bodies, state: &mut State, time: f64) {
        let each = state.turning.iter_mut().zip(&self.torque);
        for ((w, torque), inertia) in each.zip(&bodies.turning) {
            if *inertia > 0.0 {
                add_to(w, *torque, time / inertia);
            }
        }
        self.hold(state);
    }

    pub fn hold(&self, state: &mut State) {
        for (n, axes) in &self.still {
            let w = &mut state.turning[n - self.from];
            for axis in axes {
                let along = dot(*w, *axis);
                add_to(w, *axis, -along);
            }
        }
    }

    /// Lets the points that lie on surfaces turn with them, and those that go along
    /// move and turn with those that lead. After the surfaces themselves.
    pub fn follow(&self, bodies: &Bodies, state: &mut State) {
        for r in &self.rooted {
            let t = r.facet.map(|c| bodies.at(state, c as usize));
            let Some(plane) = Plane::of(t) else { continue };
            let mut out = [0.0; 3];
            for (c, slope) in r.facet.iter().zip(plane.slopes) {
                let (v, aside) = (state.v[*c as usize], cross(plane.normal, slope));
                add_to(&mut out, aside, -dot(plane.normal, v));
                add_to(&mut out, plane.normal, 0.5 * dot(aside, v));
            }
            state.turning[r.node - self.from] = out;
        }
        for m in &self.members {
            let w = state.turning[m.root - self.from];
            let arm = sub(bodies.at(state, m.node), bodies.at(state, m.root));
            let mut v = state.v[m.root];
            add_to(&mut v, cross(w, arm), 1.0);
            state.v[m.node] = v;
            state.turning[m.node - self.from] = w;
        }
    }

    /// Turns the points for a `step` in which everything has moved, and puts those
    /// that go along where they belong.
    pub fn drift(&self, bodies: &Bodies, state: &mut State, step: f64) {
        for (q, w) in state.turned.iter_mut().zip(&state.turning) {
            if *w != [0.0; 3] {
                let more = DQuat::from_scaled_axis(step * DVec3::from_array(*w));
                *q = (more * *q).normalize();
            }
        }
        for m in &self.members {
            let turned = state.turned[m.root - self.from] * DVec3::from_array(m.arm);
            let mut now = bodies.at(state, m.root);
            add_to(&mut now, turned.to_array(), 1.0);
            let off = sub(sub(now, bodies.places[m.node]), state.u[m.node]);
            add_to(&mut state.v[m.node], off, 1.0 / step);
            add_to(&mut state.u[m.node], off, 1.0);
        }
    }

    /// Puts to `quick` what the bars add to the square of the frequency of each
    /// node, by its mass.
    pub fn hurry(&self, bodies: &Bodies, state: &State, quick: &mut [f64]) {
        let mut rows = vec![[0.0; 2]; self.reach.len()];
        // A point that goes along counts with the length of the one that leads.
        let mut reach = self.reach.clone();
        for m in &self.members {
            reach[m.node - self.from] = reach[m.root - self.from];
        }
        for line in &self.lines {
            for rod in &line.rods {
                let own = rod.nodes.map(|n| reach[n - self.from]);
                let now = self.long(bodies, state, rod);
                // A slack rope pulls no one.
                let now = if line.rope {
                    larger(now, rod.length)
                } else {
                    now
                };
                let each = rod.rows(&line.section, &line.metal, now, own);
                for (n, [way, turn]) in rod.nodes.iter().zip(each) {
                    let own = &mut rows[n - self.from];
                    *own = [own[0] + way, own[1] + turn];
                }
            }
        }
        for m in &self.members {
            let [way, turn] = std::mem::take(&mut rows[m.node - self.from]);
            let (arm, reach) = (length(m.arm), reach[m.root - self.from]);
            let own = &mut rows[m.root - self.from];
            own[0] += way * (1.0 + arm / reach);
            own[1] += turn + way * arm * (reach + arm);
        }
        for r in &self.rooted {
            let turn = std::mem::take(&mut rows[r.node - self.from][1]);
            let t = r.facet.map(|c| bodies.at(state, c as usize));
            let Some(plane) = Plane::of(t) else { continue };
            let sizes = plane.slopes.map(length);
            for (c, size) in r.facet.iter().zip(sizes) {
                let mass = bodies.inertia[*c as usize];
                if mass > 0.0 {
                    quick[*c as usize] += turn * size * sizes.iter().sum::<f64>() / mass;
                }
            }
        }
        for (k, [way, turn]) in rows.into_iter().enumerate() {
            let n = self.from + k;
            let own = match (bodies.inertia[n], bodies.turning[k]) {
                (mass, turning) if mass > 0.0 && turning > 0.0 => {
                    larger(way / mass, turn / turning)
                }
                (mass, _) if mass > 0.0 => way / mass,
                // On a surface, which gets it by this mass.
                _ => way / bodies.mass[n],
            };
            quick[n] += own;
        }
    }

    /// The nodes, whose steps [`Bars::hurry`] tells.
    pub fn nodes(&self) -> std::ops::Range<usize> {
        self.from..self.from + self.reach.len()
    }

    fn long(&self, bodies: &Bodies, state: &State, rod: &Rod) -> f64 {
        let [a, b] = rod.nodes.map(|n| at(bodies, state, n));
        a.distance(b)
    }

    fn rods(&self) -> impl Iterator<Item = ([usize; 2], &Line, &Rod)> + '_ {
        let lines = self.lines.iter().enumerate();
        lines.flat_map(move |(b, line)| {
            let own = line.rods.iter().enumerate();
            own.map(move |(e, rod)| ([self.first + b, e], line, rod))
        })
    }

    pub fn cells(&self) -> usize {
        self.rods().count()
    }

    /// The first piece that is strained beyond the curve of its metal.
    pub fn beyond(&self) -> Option<([usize; 2], [f64; 2])> {
        self.rods().find_map(|(at, line, rod)| {
            let end = line.end?;
            let strain = rod.plastic();
            (strain > end * (1.0 + 1e-9)).then_some((at, [strain, end]))
        })
    }

    pub fn smallest(&self) -> f64 {
        self.rods()
            .map(|r| r.2.length)
            .fold(f64::INFINITY, f64::min)
    }

    /// See [`crate::walls::Walls::spread`].
    pub fn spread(&self, state: &State) -> f64 {
        let own = self.rods().map(|(_, _, rod)| {
            let [a, b] = rod.nodes.map(|n| state.v[n]);
            length(sub(b, a)) / rod.length
        });
        own.fold(0.0, larger)
    }

    /// The piece that is shortest for its drawn length; ropes may be slack.
    pub fn flattest(&self, bodies: &Bodies, state: &State) -> Option<([usize; 2], f64)> {
        let own = self.rods().filter(|r| !r.1.rope);
        let own = own.map(|(at, _, rod)| (at, self.long(bodies, state, rod) / rod.length));
        own.min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The plastic work of each bar.
    pub fn plastic(&self) -> impl Iterator<Item = f64> + '_ {
        (self.lines.iter()).map(|l| l.rods.iter().map(|r| r.work).sum())
    }

    /// The largest equivalent stress now with its body and piece.
    pub fn largest(&self) -> (f64, [usize; 2]) {
        let mut out = (0.0, [0; 2]);
        for (at, _, rod) in self.rods() {
            if rod.even() > out.0 {
                out = (rod.even(), at);
            }
        }
        out
    }

    /// The largest over all steps, by bar and piece.
    pub fn most(&self) -> impl Iterator<Item = Vec<MostStress>> + '_ {
        let of = |r: &Rod| MostStress {
            value: r.most[0],
            time: r.most[1],
        };
        (self.lines.iter()).map(move |l| l.rods.iter().map(of).collect())
    }

    pub fn fields<'a>(
        &'a self,
        bodies: &'a Bodies,
        state: &'a State,
    ) -> impl Iterator<Item = Fields> + 'a {
        let each = self.lines.iter().zip(&bodies.lines);
        each.map(move |(line, own)| {
            let nodes = own.first..own.first + own.nodes;
            let mut worst = vec![0.0; own.nodes];
            let mut stress = vec![[0.0; 6]; own.nodes];
            let mut strain = vec![0.0; own.nodes];
            for rod in &line.rods {
                for n in rod.nodes {
                    let k = n - own.first;
                    strain[k] = larger(strain[k], rod.plastic());
                    if rod.even() >= worst[k] {
                        worst[k] = rod.even();
                        stress[k] = in_space(rod, state.turned[n - self.from]);
                    }
                }
            }
            let turned = nodes.clone().map(|n| state.turned[n - self.from]);
            Fields {
                displacement: state.u[nodes.clone()].iter().flatten().copied().collect(),
                velocity: state.v[nodes].iter().flatten().copied().collect(),
                stress,
                plastic_strain: strain,
                whole: vec![true; line.rods.len()],
                turned: turned.map(|q| q.to_scaled_axis().to_array()).collect(),
            }
        })
    }
}

/// The stress of a rod: along it, and that of the torque across.
fn in_space(rod: &Rod, turned: DQuat) -> [f64; 6] {
    let [along, aside] = rod.now(turned);
    let [pull, turn] = rod.stress;
    let outer = |a: DVec3, b: DVec3| DMat3::from_cols(a * b.x, a * b.y, a * b.z);
    let s = outer(along, along) * pull + (outer(along, aside) + outer(aside, along)) * turn;
    let [x, y, z] = [s.x_axis, s.y_axis, s.z_axis];
    [x.x, y.y, z.z, z.y, z.x, y.x]
}

/// Mass and inertia against turning of the points of a bar: half of each piece. The
/// piece turns with its points, so its length counts there; that keeps the step as
/// long as a wave along it asks for.
pub(crate) fn weigh(bar: &Bar) -> (Vec<f64>, Vec<f64>) {
    let sum = |of: &dyn Fn(&[f64; 3]) -> f64| bar.section.parts.iter().map(of).sum::<f64>();
    let area = sum(&|p| p[2]);
    let deep = larger(sum(&|p| p[2] * p[0] * p[0]), sum(&|p| p[2] * p[1] * p[1])) / area;
    let mut mass = vec![0.0; bar.points.len()];
    let mut turning = vec![0.0; bar.points.len()];
    for (n, ends) in bar.points.windows(2).enumerate() {
        let long = length(sub(ends[1], ends[0]));
        let half = 0.5 * bar.density * area * long;
        for k in [n, n + 1] {
            mass[k] += half;
            if !bar.rope {
                turning[k] += half * (long * long / 12.0 + deep);
            }
        }
    }
    (mass, turning)
}
