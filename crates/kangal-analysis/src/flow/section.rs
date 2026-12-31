// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow computed on a section only: in a slab one cell thick for what goes on alike along x, y
//! or z, or in a slice of a few degrees for what is round. The cells are the same as in space;
//! what comes out is counted up to one metre, or to the whole way round, and shown all over the
//! bodies (docs/design/flow-sections.md).

use super::case::{FlowCase, FluidPlace, Stirred, Warmth};
use super::conditions::{Closed, Shut};
use super::zones::ZoneDoes;
use super::{passage::area, PER_MM};
use crate::AnalysisError;
use glam::{DMat3, DVec3};
use kangal_field::{WallMap, WallPiece, WallState};
use kangal_flow::{
    Around, Condition, Fineness, Flow, Mesh, Opening, Place, Room, Slab, Turbulence, Walls,
};
use std::f64::consts::{PI, TAU};

/// What the room is computed on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    /// Square to an axis (0 to 2), at this place on it, mm.
    Flat { axis: usize, at: f64 },
    /// Around this axis, mm.
    Round { through: DVec3, axis: DVec3 },
}

/// The angle of a slice, two cells wide: over it a circle is shorter by a straight side by a
/// part of 3e-4.
const ANGLE: f64 = 5.0 * PI / 180.0;
/// The slice begins at this part of its radius, for cells need a side there.
const CORE: f64 = 0.01;
/// Places of the flow that are turned to see whether the bodies are round.
const ASKED: usize = 4000;
/// By so many angles each.
const AROUND: u32 = 12;
/// How far the room of a stream goes on beside, before and behind the bodies, in their size.
const BESIDE: f64 = 4.0;
const BEFORE: f64 = 4.0;
const BEHIND: f64 = 10.0;

/// The section of a room.
#[derive(Clone, Debug)]
pub(super) struct Cut {
    shape: Shape,
    /// What passes the section times this is what passes the whole.
    whole: f64,
    /// Of the openings the part that lies in the section.
    shares: Vec<f64>,
    room: Room,
    slab: Option<Slab>,
    keep: [bool; 3],
    /// How long the bodies are across it, m.
    long: f64,
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    /// The middle of the slab along its axis, m.
    Flat { axis: usize, at: f64 },
    /// Unit vectors: the axis, and the way out in the middle of the slice.
    Round {
        through: DVec3,
        axis: DVec3,
        out: DVec3,
    },
}

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.to_owned())
}

/// What cannot be computed on a section.
fn check(case: &FlowCase, section: &Section) -> Result<(), AnalysisError> {
    let solid = case.warmth.heating().is_some_and(|h| h.solid.is_some());
    if solid {
        return Err(refused(
            "the heat inside the bodies is not computed on a section: compute the flow in space, \
             or without the heat in the bodies",
        ));
    }
    if case.grains.is_some() {
        return Err(refused(
            "grains fly in all ways: compute the flow in space to follow them",
        ));
    }
    let turns =
        |z: &super::zones::InZone| matches!(z.does, ZoneDoes::Turns(..) | ZoneDoes::Bladed(_));
    if case.zones.iter().any(turns) {
        return Err(refused(
            "what turns, as a fan or a wheel, is the same neither along an axis nor all around \
             it: compute the flow in space",
        ));
    }
    if case
        .zones
        .iter()
        .any(|z| matches!(z.does, ZoneDoes::BlowsBy { .. }))
    {
        return Err(refused(
            "a fan that follows its curve moves an amount, and a section holds only a part of it: \
             give it a rise of pressure, or compute the flow in space",
        ));
    }
    check_ways(case, section)?;
    let gravity = match &case.warmth {
        Warmth::Rising(_, g) => *g,
        _ => DVec3::ZERO,
    };
    let stream = match case.place {
        FluidPlace::Around(s) => s.velocity,
        _ => DVec3::ZERO,
    };
    match section {
        Section::Flat { axis, at } => {
            if *axis > 2 || !at.is_finite() {
                return Err(AnalysisError::BadInput("the place of the section"));
            }
            let along = |v: DVec3| v[*axis].abs() > 1e-6 * v.length();
            if along(stream) || along(gravity) {
                return Err(refused(
                    "the stream and what falls have to go along the flat section, not through it",
                ));
            }
        }
        Section::Round { through, axis } => {
            if !(through.is_finite() && axis.is_finite() && axis.length() > 0.0) {
                return Err(AnalysisError::BadInput("the axis of the section"));
            }
            let aside = |v: DVec3| v.cross(axis.normalize()).length() > 1e-6 * v.length();
            if aside(stream) || aside(gravity) {
                return Err(refused(
                    "the stream and what falls have to go along the axis of the round section: \
                     from another side the flow is not the same all around",
                ));
            }
            if case.runs.eddies.by == Turbulence::Stresses
                && !matches!(case.turbulence, Stirred::Never | Stirred::Frictionless)
            {
                return Err(refused(
                    "one equation for each stress is not computed on a round section: choose \
                     other equations of the turbulence",
                ));
            }
            if case.gas.is_some() {
                return Err(refused(
                    "a gas that is pressed together is not computed on a round section yet: \
                     compute it in space",
                ));
            }
        }
    }
    if let FluidPlace::Around(s) = case.place {
        if matches!(section, Section::Round { .. }) && (s.ground.is_some() || s.mirror.is_some()) {
            return Err(refused(
                "a ground or a mirror beside the bodies is not the same all around the axis",
            ));
        }
    }
    Ok(())
}

/// Refuses zones that push or hold in a way that leads out of the section.
fn check_ways(case: &FlowCase, section: &Section) -> Result<(), AnalysisError> {
    let stays = |z: &super::zones::InZone| {
        let (ZoneDoes::Blows { along, .. }
        | ZoneDoes::Plate { along, .. }
        | ZoneDoes::Guides { along, .. }) = z.does
        else {
            return true;
        };
        let off = match section {
            Section::Flat { axis, .. } => along.to_array().get(*axis).map_or(0.0, |v| v.abs()),
            Section::Round { axis, .. } => along.cross(axis.normalize_or_zero()).length(),
        };
        off <= 1e-6 * along.length()
    };
    if case.zones.iter().all(stays) {
        return Ok(());
    }
    Err(refused(
        "a fan, a plate or a honeycomb has to stand along the section, on a round one along its \
         axis: else the flow is not the same beside the section",
    ))
}

impl Cut {
    /// `nodes`: points of the skins, mm; `near`: the size of the cells, m.
    pub fn of(
        case: &FlowCase,
        (walls, nodes): (&dyn Walls, &[DVec3]),
        closed: &Closed,
        near: f64,
    ) -> Result<Option<Cut>, AnalysisError> {
        let Some(section) = &case.cells.section else {
            return Ok(None);
        };
        check(case, section)?;
        let mut out = match *section {
            Section::Flat { axis, at } => flat(case, walls, axis, at * PER_MM, near),
            Section::Round { through, axis } => {
                let through = through * PER_MM;
                let axis = axis.normalize();
                round(case, nodes, (through, axis))
            }
        }?;
        out.shares = (closed.openings.iter()).map(|o| out.share(o)).collect();
        for (end, e) in case.ends.iter().enumerate() {
            let own = closed.openings.iter().zip(&out.shares);
            let mut own = own.filter(|(o, _)| o.end == end);
            if !e.faces.is_empty() && !own.any(|(_, s)| *s > 0.0) {
                return Err(AnalysisError::Condition(format!(
                    "inlet or opening number {} does not meet the section the flow is computed on",
                    end + 1
                )));
            }
        }
        let openings = |room: &mut Vec<Opening>| {
            let own = closed.openings.iter().zip(&out.shares);
            *room = own
                .filter(|(_, s)| **s > 0.0)
                .map(|(o, _)| o.plane.clone())
                .collect();
        };
        match &mut out.room {
            Room::Inside(own) | Room::Box { openings: own, .. } => openings(own),
            Room::Around(a) => openings(&mut a.openings),
        }
        Ok(Some(out))
    }

    /// The part of an opening that lies in the section.
    fn share(&self, o: &Shut) -> f64 {
        let sides: Vec<(DVec3, DVec3)> = match self.shape {
            Shape::Flat { axis, .. } => {
                let Some(s) = self.slab else { return 1.0 };
                let on = DVec3::AXES[axis];
                vec![(on * s.low, on), (on * s.high, -on)]
            }
            Shape::Round { through, axis, out } => {
                let side = |angle: f64| {
                    let turned = DMat3::from_axis_angle(axis, angle) * out;
                    axis.cross(turned)
                };
                vec![(through, side(-0.5 * ANGLE)), (through, -side(0.5 * ANGLE))]
            }
        };
        let mut plane = o.plane.clone();
        for ring in &mut plane.rim {
            for (at, into) in &sides {
                *ring = clipped(ring, *at, *into);
            }
        }
        plane.rim.retain(|r| r.len() > 2);
        if plane.rim.is_empty() {
            return 0.0;
        }
        (area(&plane) / o.area).clamp(0.0, 1.0)
    }

    pub fn room(&self) -> Room {
        self.room.clone()
    }

    pub fn put_into(&self, fine: &mut Fineness) {
        fine.slab = self.slab;
        fine.keep = self.keep;
        if let Room::Around(a) = &self.room {
            // Two cells stand beside each other in the slice, however small the others are.
            fine.size.y = a.angle * a.radius[1];
            // Flat cells do not go round.
            fine.layers = None;
        }
    }

    pub fn is_round(&self) -> bool {
        matches!(self.shape, Shape::Round { .. })
    }

    /// Refuses walls that are not the same all around the axis where the fluid is, with a place
    /// where they are not. `straight`: pieces a circle of the walls has.
    pub fn check_round(
        &self,
        walls: &dyn Walls,
        mesh: &Mesh,
        straight: usize,
    ) -> Result<(), AnalysisError> {
        let Shape::Round { through, axis, .. } = self.shape else {
            return Ok(());
        };
        let on_walls = mesh.bounds.iter().filter_map(|b| match b.place {
            Place::Wall(_) => Some(mesh.bound_centre(b)),
            _ => None,
        });
        let middles = mesh.centre[..mesh.fluid].iter().copied();
        let count = mesh.bounds.len() + mesh.fluid;
        let asked = on_walls
            .chain(middles)
            .step_by(count.div_ceil(ASKED).max(1));
        for (i, p) in asked.enumerate() {
            let own = walls.nearest(p).distance;
            let way = p - through;
            let r = way.cross(axis).length();
            // The straight pieces of a wall leave its circle by a part of its radius.
            let slack = 3.0 * (r + own.abs()) * (1.0 - (PI / straight as f64).cos());
            // Other angles at each place, so that no hole hides between them.
            let begins = (0.618_034 * i as f64).fract();
            for k in 0..AROUND {
                let angle = TAU * (f64::from(k) + begins) / f64::from(AROUND);
                let turned = through + DMat3::from_axis_angle(axis, angle) * way;
                let there = walls.nearest(turned).distance;
                if (there - own).abs() > slack {
                    let p = turned / PER_MM;
                    return Err(AnalysisError::Condition(format!(
                        "the walls of the flow are not round about the axis of the section: near \
                         ({:.1}, {:.1}, {:.1}) mm there is something that is not all around, as a \
                         hole, a leg or a blade. Compute the flow in space",
                        p.x, p.y, p.z
                    )));
                }
            }
        }
        Ok(())
    }

    /// How many a halved cell becomes.
    pub const PIECES: usize = 4;

    /// The conditions at the sides of the section, and those of openings by the part of them
    /// that is in it.
    pub fn conditions(
        &self,
        all: &mut Vec<(Place, Condition)>,
        closed: &Closed,
        touched: &[Place],
    ) {
        for (place, condition) in all.iter_mut() {
            if let (Place::Opening(id), Condition::VolumeFlow(q, _)) = (*place, condition) {
                let own = closed.openings.iter().position(|o| o.plane.id == id);
                *q *= own.map_or(1.0, |i| self.shares[i]);
            }
        }
        let slips = |k: usize| (Place::Side(k as u8), Condition::Symmetry);
        match self.shape {
            Shape::Flat { axis, .. } => all.extend([slips(2 * axis), slips(2 * axis + 1)]),
            Shape::Round { axis, .. } => {
                // The two ends of the box of a stream become those along the axis.
                let mut enters = None;
                let mut leaves = None;
                all.retain(|(place, c)| {
                    if !matches!(place, Place::Side(_)) {
                        return true;
                    }
                    match c {
                        Condition::Velocity(..) => enters = Some(c.clone()),
                        Condition::Pressure(..) | Condition::OpenAir(..) => {
                            leaves = Some(c.clone())
                        }
                        _ => {}
                    }
                    false
                });
                all.extend([slips(0), slips(1)]);
                let up = match &enters {
                    Some(Condition::Velocity(kangal_flow::Velocity::Vector(v), _)) => {
                        v.dot(axis) > 0.0
                    }
                    _ => true,
                };
                let (first, last) = if up { (4, 5) } else { (5, 4) };
                // Without a stream both ends are open.
                let enters = enters.or_else(|| leaves.clone());
                all.extend(enters.map(|c| (Place::Side(first), c)));
                all.extend(leaves.map(|c| (Place::Side(last), c)));
            }
        }
        all.retain(|(p, _)| touched.binary_search(p).is_ok());
    }

    /// Where a place of the whole is found in the section, both in m, and what turns the vectors
    /// there back.
    pub fn first(&self, p: DVec3) -> (DVec3, DMat3) {
        match self.shape {
            Shape::Flat { axis, at } => {
                let mut own = p;
                own[axis] = at;
                (own, DMat3::IDENTITY)
            }
            Shape::Round { through, axis, out } => {
                let way = p - through;
                let along = axis * way.dot(axis);
                let from = (way - along).try_normalize().unwrap_or(out);
                let own = through + along + out * (way - along).length();
                let angle = out.cross(from).dot(axis).atan2(out.dot(from));
                (own, DMat3::from_axis_angle(axis, angle))
            }
        }
    }

    /// What passes and what is followed, counted up to the whole. `amounts`: which of the
    /// numbers that are followed are amounts that pass.
    pub fn count_up(&self, flow: &mut Flow, amounts: &[usize]) {
        for o in &mut flow.openings {
            o.area *= self.whole;
            o.volume_flow *= self.whole;
            o.mass_flow *= self.whole;
            o.heat *= self.whole;
        }
        // The first three are the force.
        for r in &mut flow.rounds {
            if let [x, y, z, ..] = &mut r.watched[..] {
                [*x, *y, *z] = self.force(DVec3::new(*x, *y, *z)).to_array();
            }
            for k in amounts {
                if let Some(v) = r.watched.get_mut(*k) {
                    *v *= self.whole;
                }
            }
        }
    }

    /// An amount of the section for the whole.
    pub fn amount(&self, v: f64) -> f64 {
        v * self.whole
    }

    pub fn force(&self, f: DVec3) -> DVec3 {
        self.whole
            * match self.shape {
                Shape::Flat { axis, .. } => {
                    let mut own = f;
                    own[axis] = 0.0;
                    own
                }
                // All around only that along the axis is left.
                Shape::Round { axis, .. } => axis * f.dot(axis),
            }
    }

    /// The moment about the zero of the part from the force and the moment about it.
    pub fn moment(&self, force: DVec3, moment: DVec3) -> DVec3 {
        match self.shape {
            Shape::Flat { axis, .. } => DVec3::AXES[axis] * moment[axis] * self.whole,
            Shape::Round { through, axis, .. } => {
                let own = moment - through.cross(force);
                axis * own.dot(axis) * self.whole + through.cross(self.force(force))
            }
        }
    }

    /// The area in the way of a stream that belongs to these forces, m².
    pub fn seen(&self, area: f64) -> f64 {
        match self.shape {
            Shape::Flat { .. } => area / self.long.max(f64::MIN_POSITIVE),
            Shape::Round { .. } => area,
        }
    }

    /// What the walls in the section know, on all triangles of the bodies.
    pub fn all_over(&self, own: &WallState, skins: &super::Skins) -> WallState {
        let map = WallMap::new(own);
        let warm = !own.temperature.is_empty();
        let mut out = WallState::default();
        for (t, corners) in skins.triangles.iter().enumerate() {
            let [a, b, c] = corners.map(|n| skins.nodes[n as usize]);
            let middle = (a + b + c) / 3.0;
            let (at, back) = self.first(middle * PER_MM);
            let (body, face) = (skins.body[t], skins.faces[t]);
            let Some(v) = map.at(body, face, (at / PER_MM).to_array()) else {
                continue;
            };
            out.pieces.push(WallPiece {
                body,
                face,
                centre: middle.to_array(),
                area: (0.5 * (b - a).cross(c - a)).to_array(),
            });
            out.pressure.push(v.pressure);
            out.shear
                .push((back * DVec3::from_array(v.shear)).to_array());
            if warm {
                out.temperature.push(v.temperature);
                out.around.push(v.around);
                out.flux.push(v.flux);
                out.film.push(v.film);
            }
        }
        out
    }

    /// What a reader of the numbers has to know.
    pub fn told(&self, case: &FlowCase) -> Vec<String> {
        let around = matches!(case.place, FluidPlace::Around(_));
        match self.shape {
            Shape::Flat { axis, at } => {
                let name = ["x", "y", "z"][axis];
                let mut out = vec![format!(
                    "Computed on a flat section at {name} = {:.1} mm: amounts, forces and heat \
                     are those of 1 m along {name}. Nothing of the ends of the bodies is in it; an \
                     amount typed for an inlet is that of the whole inlet as it is drawn",
                    at / PER_MM
                )];
                if around {
                    out.push(
                        "On a flat section eddies are all as long as the body: behind a thick body \
                         they swing more strongly than real ones, which break up. Take its forces \
                         for long slender bodies only"
                            .to_owned(),
                    );
                }
                out
            }
            Shape::Round { .. } => {
                let mut out = vec![
                    "Computed on a slice of a round flow: amounts, forces and heat are those of \
                     all the way around. A jet that bends aside, and a wake that swings, as behind \
                     blunt bodies above a Reynolds number of about 200, cannot come out so"
                        .to_owned(),
                ];
                if case.cells.flat.is_some() {
                    out.push(
                        "Thin layers on the walls are not made on a round section: smaller cells \
                         at the walls do instead"
                            .to_owned(),
                    );
                }
                out
            }
        }
    }
}

fn flat(
    case: &FlowCase,
    walls: &dyn Walls,
    axis: usize,
    at: f64,
    near: f64,
) -> Result<Cut, AnalysisError> {
    let (low, high) = walls.bounds();
    if !(low[axis]..=high[axis]).contains(&at) {
        return Err(refused("the flat section lies beside the bodies"));
    }
    let slab = Slab {
        axis,
        low: at - 0.5 * near,
        high: at + 0.5 * near,
    };
    let mut keep = [false; 3];
    keep[axis] = true;
    Ok(Cut {
        shape: Shape::Flat { axis, at },
        whole: 1.0 / near,
        shares: Vec::new(),
        room: super::region::whole_room(case, (low, high)),
        slab: Some(slab),
        keep,
        long: high[axis] - low[axis],
    })
}

fn round(
    case: &FlowCase,
    nodes: &[DVec3],
    (through, axis): (DVec3, DVec3),
) -> Result<Cut, AnalysisError> {
    let start = (0.0, f64::INFINITY, f64::NEG_INFINITY);
    let (far, low, high) = nodes.iter().fold(start, |(r, l, h), p| {
        let way = *p * PER_MM - through;
        let z = way.dot(axis);
        (f64::max(r, way.cross(axis).length()), l.min(z), h.max(z))
    });
    if !(far > 0.0 && high > low) {
        return Err(AnalysisError::BadInput("the size of the bodies"));
    }
    let (inside, outer, along) = match case.place {
        FluidPlace::Around(s) => {
            let size = f64::max(2.0 * far, high - low);
            let [before, behind] = match s.velocity.dot(axis) >= 0.0 {
                true => [BEFORE, BEHIND],
                false => [BEHIND, BEFORE],
            };
            let along = [low - before * size, high + behind * size];
            (false, far + BESIDE * size, along)
        }
        _ => (true, far, [low, high]),
    };
    let out = axis.any_orthonormal_vector();
    Ok(Cut {
        shape: Shape::Round { through, axis, out },
        whole: TAU / ANGLE,
        shares: Vec::new(),
        room: Room::Around(Around {
            through,
            axis,
            from: DMat3::from_axis_angle(axis, -0.5 * ANGLE) * out,
            angle: ANGLE,
            radius: [CORE * outer.min(far), outer],
            along,
            openings: Vec::new(),
            inside,
        }),
        slab: None,
        keep: [false, true, false],
        long: high - low,
    })
}

/// What of a closed line lies on the side of a plane that `into` points to.
fn clipped(ring: &[DVec3], at: DVec3, into: DVec3) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(ring.len() + 2);
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let [da, db] = [a, b].map(|p| (*p - at).dot(into));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(a.lerp(*b, da / (da - db)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_is_cut_by_planes() {
        let ring = [
            DVec3::ZERO,
            DVec3::X * 2.0,
            DVec3::new(2.0, 2.0, 0.0),
            DVec3::Y * 2.0,
        ];
        let half = clipped(&ring, DVec3::X * 0.5, DVec3::X);
        assert_eq!(half.len(), 4);
        assert!(half.iter().all(|p| p.x >= 0.5));
        assert!(clipped(&ring, DVec3::X * 3.0, DVec3::X).is_empty());
    }

    #[test]
    fn a_place_all_around_is_found_in_the_slice() {
        let cut = Cut {
            shape: Shape::Round {
                through: DVec3::X,
                axis: DVec3::Z,
                out: DVec3::X,
            },
            whole: 72.0,
            shares: Vec::new(),
            room: Room::Inside(Vec::new()),
            slab: None,
            keep: [false, true, false],
            long: 1.0,
        };
        let (p, back) = cut.first(DVec3::new(1.0, 3.0, 5.0));
        assert!((p - DVec3::new(4.0, 0.0, 5.0)).length() < 1e-12);
        assert!((back * DVec3::X - DVec3::Y).length() < 1e-12);
        let f = cut.force(DVec3::new(3.0, 1.0, 2.0));
        assert!((f - DVec3::Z * 144.0).length() < 1e-12);
        // A pull of 1 along y at a distance of 2 from the axis turns by 2.
        let m = cut.moment(DVec3::Y, DVec3::new(3.0, 0.0, 0.0).cross(DVec3::Y));
        assert!((m - DVec3::Z * 144.0).length() < 1e-9, "{m}");
    }
}
