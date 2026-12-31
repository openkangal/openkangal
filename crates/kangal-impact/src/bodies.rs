// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies side by side: their nodes counted one body after the other, the
//! masses, and where everything is.

use crate::shares::Shares;
use crate::vec3::{add, cross, doubled, length, sub, V3};
use crate::{ImpactError, Study};
use glam::DQuat;
use kangal_fe::nonlinear::{Answered, Law, Particles, PointMemory, Sharing, MOST_NODES};
use kangal_field::ElementType;

/// A body in elements.
pub(crate) struct Solid {
    pub particles: Particles,
    /// Its first node over all bodies.
    pub first: usize,
    pub nodes: usize,
    pub density: f64,
    shares: Shares,
    /// What each element weighs against that; empty: all as they are.
    pub heavier: Vec<f64>,
    /// It does not bend.
    pub rigid: bool,
    /// Longitudinal waves run with this speed.
    pub sound: f64,
}

/// Where the nodes of a thin wall are; what it does is in `walls.rs`.
pub(crate) struct Sheet {
    pub first: usize,
    pub nodes: usize,
    /// By nodes over all bodies.
    pub triangles: Vec<[u32; 3]>,
    /// Half the thickness of each triangle.
    pub half: Vec<f64>,
}

/// Where the points of a bar are; what it does is in `bars.rs`.
pub(crate) struct Line {
    pub first: usize,
    pub nodes: usize,
    /// Half its thickness for what it touches.
    pub half: f64,
    /// The mean length of its pieces.
    pub size: f64,
}

/// What an element knows of itself.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    /// One for each of its points.
    pub memory: Vec<PointMemory>,
    /// Not broken.
    pub whole: bool,
    /// Its present volume over the undeformed one.
    pub ratio: f64,
    pub answered: Answered,
    /// All its elastic energy.
    pub elastic: f64,
    /// The mean stress of the viscosity, what it takes per second, and what
    /// it took in the last step.
    pub viscous: f64,
    pub smoothing: f64,
    pub smoothed: f64,
    /// The largest equivalent stress so far and its time.
    pub most: [f64; 2],
}

impl Cell {
    fn new(points: usize) -> Cell {
        Cell {
            memory: vec![PointMemory::NEW; points],
            whole: true,
            ratio: 1.0,
            answered: Answered::default(),
            elastic: 0.0,
            viscous: 0.0,
            smoothing: 0.0,
            smoothed: 0.0,
            most: [0.0; 2],
        }
    }
}

/// What changes with the time.
pub(crate) struct State {
    /// Displacement and velocity of every node.
    pub u: Vec<V3>,
    pub v: Vec<V3>,
    /// Per body its elements.
    pub cells: Vec<Vec<Cell>>,
    /// Where the change of volume is shared at nodes: the factor on the ratio
    /// of the volumes of the whole elements around a node that keeps its
    /// pressure as it was when others there broke.
    pub kept: Vec<f64>,
    /// How fast each point of the bars turns, and how far it has turned.
    pub turning: Vec<V3>,
    pub turned: Vec<DQuat>,
}

pub(crate) struct Bodies {
    pub solids: Vec<Solid>,
    /// They are numbered after the solids, and their nodes come after theirs.
    pub sheets: Vec<Sheet>,
    /// These come last.
    pub lines: Vec<Line>,
    /// The undeformed place and the mass of every node.
    pub places: Vec<V3>,
    pub mass: Vec<f64>,
    /// The mass that moves by itself: none at nodes that follow others.
    pub inertia: Vec<f64>,
    /// The mass at nodes of rigid bodies, which move as one.
    pub led: Vec<f64>,
    /// The inertia of each point of the bars against turning; none for one that is
    /// turned by others, and in a rope.
    pub turning: Vec<f64>,
}

impl Bodies {
    pub fn new(study: &Study) -> Result<(Bodies, State), ImpactError> {
        let mut out = Bodies {
            solids: Vec::new(),
            sheets: Vec::new(),
            lines: Vec::new(),
            turning: Vec::new(),
            places: Vec::new(),
            mass: Vec::new(),
            inertia: Vec::new(),
            led: Vec::new(),
        };
        let mut state = State {
            u: Vec::new(),
            v: Vec::new(),
            cells: Vec::new(),
            kept: Vec::new(),
            turning: Vec::new(),
            turned: Vec::new(),
        };
        for body in &study.bodies {
            body.law.check(&body.name, true)?;
            if matches!(&body.law, Law::Own(own) if own.about().stiffens) {
                return Err(ImpactError::Input(
                    "a material that becomes stiffer than it begins cannot be stepped through an \
                     impact: the length of a step rests on its stiffness at the start",
                ));
            }
            if body.law.is_slow() {
                return Err(ImpactError::Input(
                    "an impact is over before anything creeps or relaxes: take the law without it",
                ));
            }
            if !(body.density > 0.0 && body.density.is_finite()) {
                return Err(ImpactError::Input("every body needs a density above zero"));
            }
            let refused = |error| ImpactError::Body {
                body: body.name.clone(),
                error,
            };
            let particles = Particles::new(&body.mesh, &body.law).map_err(refused)?;
            let shares = Shares::of(&body.mesh).map_err(refused)?;
            let nodes = body.mesh.nodes.len();
            let stiff = body.law.bulk() + 4.0 / 3.0 * body.law.shear();
            let solid = Solid {
                first: out.places.len(),
                nodes,
                density: body.density,
                shares,
                heavier: Vec::new(),
                rigid: study.rigid.contains(&out.solids.len()),
                sound: (stiff / body.density).sqrt(),
                particles,
            };
            out.mass.extend(masses(&solid));
            out.places.extend_from_slice(&body.mesh.nodes);
            let moved = |n: usize| body.displacement.get(3 * n..3 * n + 3);
            if !(body.displacement.is_empty() || body.displacement.len() == 3 * nodes) {
                return Err(ImpactError::Input(
                    "a start needs a displacement for every node",
                ));
            }
            for (n, x) in body.mesh.nodes.iter().enumerate() {
                let u = moved(n).map_or([0.0; 3], |u| [u[0], u[1], u[2]]);
                let turned = |s: &crate::Spin| cross(s.speed, sub(add(*x, u), s.point));
                state.v.push(add(
                    body.velocity,
                    body.spin.as_ref().map_or([0.0; 3], turned),
                ));
                state.u.push(u);
            }
            let points = (0..solid.particles.elements()).map(|e| solid.particles.points(e));
            state.cells.push(points.map(Cell::new).collect());
            out.solids.push(solid);
        }
        for wall in &study.walls {
            out.add_wall(wall, &mut state)?;
        }
        for bar in &study.bars {
            out.add_bar(bar, &mut state)?;
        }
        if out.solids.is_empty() && out.sheets.is_empty() && out.lines.is_empty() {
            return Err(ImpactError::Input("there is no body"));
        }
        if !state
            .u
            .iter()
            .chain(&state.v)
            .flatten()
            .all(|v| v.is_finite())
        {
            return Err(ImpactError::Input("the motion at the start is not usable"));
        }
        if study.rigid.iter().any(|b| *b >= out.solids.len()) {
            return Err(ImpactError::Input("a rigid body that is not there"));
        }
        out.inertia = out.mass.clone();
        out.led = vec![0.0; out.mass.len()];
        state.kept = vec![1.0; out.mass.len()];
        Ok((out, state))
    }

    /// A third of the mass of each triangle sits at each of its corners.
    fn add_wall(&mut self, wall: &crate::Wall, state: &mut State) -> Result<(), ImpactError> {
        wall.check()?;
        let (first, nodes) = (self.places.len(), wall.points.len());
        let mut mass = vec![0.0; nodes];
        for (t, thickness) in wall.triangles.iter().zip(&wall.thickness) {
            let area = 0.5 * length(doubled(t.map(|n| wall.points[n as usize])));
            let own = wall.density * thickness * area / 3.0;
            t.iter().for_each(|n| mass[*n as usize] += own);
        }
        if !mass.iter().all(|m| *m > 0.0) {
            return Err(ImpactError::Input("a triangle of a wall has no area"));
        }
        for (n, x) in wall.points.iter().enumerate() {
            let turned = |s: &crate::Spin| cross(s.speed, sub(*x, s.point));
            let turned = wall.spin.as_ref().map_or([0.0; 3], turned);
            let own = wall.started.get(n).copied().unwrap_or([0.0; 3]);
            state.v.push(add(add(wall.velocity, own), turned));
            state.u.push([0.0; 3]);
        }
        self.mass.extend(mass);
        self.places.extend_from_slice(&wall.points);
        self.sheets.push(Sheet {
            first,
            nodes,
            triangles: (wall.triangles.iter())
                .map(|t| t.map(|n| first as u32 + n))
                .collect(),
            half: wall.thickness.iter().map(|h| 0.5 * h).collect(),
        });
        Ok(())
    }

    fn add_bar(&mut self, bar: &crate::Bar, state: &mut State) -> Result<(), ImpactError> {
        bar.check()?;
        let (mass, turning) = crate::bars::weigh(bar);
        let (first, nodes) = (self.places.len(), bar.points.len());
        for n in 0..nodes {
            let [v, w] = bar.started.get(n).copied().unwrap_or_default();
            state.v.push(add(bar.velocity, v));
            state.u.push([0.0; 3]);
            state.turning.push(if bar.rope { [0.0; 3] } else { w });
            state.turned.push(DQuat::IDENTITY);
        }
        let ends = bar.points.windows(2);
        let long: f64 = ends.map(|p| length(sub(p[1], p[0]))).sum();
        self.mass.extend(mass);
        self.turning.extend(turning);
        self.places.extend_from_slice(&bar.points);
        self.lines.push(Line {
            first,
            nodes,
            half: bar.section.radius,
            size: long / (nodes - 1) as f64,
        });
        Ok(())
    }

    /// The first node that belongs to no solid.
    pub fn thin(&self) -> usize {
        let lines = || self.lines.first().map(|l| l.first);
        let sheets = self.sheets.first().map(|s| s.first);
        sheets.or_else(lines).unwrap_or(self.places.len())
    }

    /// The first node of a body, a wall or a bar and how many it has.
    pub fn span(&self, body: usize) -> Option<(usize, usize)> {
        match body.checked_sub(self.solids.len()) {
            None => self.solids.get(body).map(|s| (s.first, s.nodes)),
            Some(wall) => match wall.checked_sub(self.sheets.len()) {
                None => self.sheets.get(wall).map(|s| (s.first, s.nodes)),
                Some(bar) => self.lines.get(bar).map(|l| (l.first, l.nodes)),
            },
        }
    }

    /// The spans of all of them.
    pub fn spans(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let solids = self.solids.iter().map(|s| (s.first, s.nodes));
        let sheets = self.sheets.iter().map(|s| (s.first, s.nodes));
        let lines = self.lines.iter().map(|l| (l.first, l.nodes));
        solids.chain(sheets).chain(lines)
    }

    /// Finds the masses again after elements became heavier.
    pub fn weigh(&mut self) {
        let thin = self.thin();
        let mut mass: Vec<f64> = self.solids.iter().flat_map(masses).collect();
        mass.extend_from_slice(&self.mass[thin..]);
        self.mass = mass;
        self.inertia.clone_from(&self.mass);
    }

    /// Where node `n` is now.
    pub fn at(&self, state: &State, n: usize) -> V3 {
        add(self.places[n], state.u[n])
    }
}

impl Solid {
    /// The displacements of the nodes of element `e`.
    pub fn moved(&self, u: &[V3], e: usize) -> [V3; MOST_NODES] {
        let mut out = [[0.0; 3]; MOST_NODES];
        for (o, &n) in out.iter_mut().zip(self.particles.element(e)) {
            *o = u[self.first + n as usize];
        }
        out
    }

    /// The length over which an element resolves a wave: the edge of the even
    /// one with its volume, half of it with middle nodes.
    pub fn length(&self, e: usize) -> f64 {
        let ty = self.particles.element_type(e);
        let cube = match ty.linear() {
            ElementType::Hex8 => 1.0,
            ElementType::Wedge6 => 4.0 / 3f64.sqrt(),
            ElementType::Pyramid5 => 3.0 * 2f64.sqrt(),
            _ => 6.0 * 2f64.sqrt(),
        };
        let edge = (cube * self.volume(e)).cbrt();
        if ty.is_parabolic() {
            0.5 * edge
        } else {
            edge
        }
    }

    /// The equivalent plastic strain and the plastic work of element `e`, as
    /// means over its volume.
    pub fn flowed(&self, e: usize, cell: &Cell) -> [f64; 2] {
        let mut sum = [0.0; 3];
        for (p, m) in cell.memory.iter().enumerate() {
            let volume = self.particles.point(e, p).0;
            sum[0] += volume * m.gathered;
            sum[1] += volume * m.work;
            sum[2] += volume;
        }
        [sum[0] / sum[2], sum[1] / sum[2]]
    }

    /// The number `k` of the law of its own of element `e`, a mean over its
    /// volume.
    pub fn number(&self, e: usize, cell: &Cell, k: usize) -> f64 {
        let mut sum = [0.0; 2];
        for (p, m) in cell.memory.iter().enumerate() {
            let volume = self.particles.point(e, p).0;
            sum[0] += volume * m.number(k);
            sum[1] += volume;
        }
        sum[0] / sum[1]
    }

    /// The mass of element `e`.
    pub fn weight(&self, e: usize) -> f64 {
        let more = self.heavier.get(e).copied().unwrap_or(1.0);
        more * self.density * self.volume(e)
    }

    pub fn volume(&self, e: usize) -> f64 {
        let points = 0..self.particles.points(e);
        points.map(|p| self.particles.point(e, p).0).sum()
    }

    /// The part of the mass of an element at its node `a`.
    pub fn part(&self, e: usize, a: usize) -> f64 {
        self.shares.part(e, self.particles.element(e).len(), a)
    }

    /// Does element `e` share its change of volume at its nodes?
    pub fn at_nodes(&self, e: usize) -> bool {
        self.particles.sharing(e) == Sharing::Node
    }

    /// Does any element?
    pub fn any_at_nodes(&self) -> bool {
        self.particles.any_shares(Sharing::Node)
    }
}

fn masses(solid: &Solid) -> Vec<f64> {
    let mut out = vec![0.0; solid.nodes];
    for e in 0..solid.particles.elements() {
        let mass = solid.weight(e);
        for (a, &n) in solid.particles.element(e).iter().enumerate() {
            out[n as usize] += mass * solid.part(e, a);
        }
    }
    out
}
