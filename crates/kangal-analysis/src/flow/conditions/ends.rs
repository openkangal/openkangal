// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds at the openings of a passage and at the sides of the box of a stream.

use super::density_of;
use super::openings::{Closed, Shut};
use crate::flow::case::{FlowCase, Passes, Stream};
use glam::DVec3;
use kangal_flow::{Condition, Entering, Motion, Place, Velocity, Wall};
use std::sync::Arc;

pub(super) fn at_end(case: &FlowCase, closed: &Closed, o: &Shut) -> Condition {
    let end = &case.ends[o.end];
    let enters = Entering {
        temperature: end.temperature,
        substance: end.share,
        gases: end.gases,
        ..Entering::default()
    };
    let whole = closed.of_end(o.end).1;
    let speed = match end.passes {
        Passes::Speed(v) => v,
        Passes::Volume(q) => q / whole,
        Passes::Mass(m) => m / density_of(case, o) / whole,
        Passes::Open(_) => 0.0,
    };
    let enters = match end.more.stir {
        Some(stir) if speed > 0.0 => stirred(enters, stir, speed, o, case),
        _ => enters,
    };
    if speed > 0.0 && end.more.swirl != 0.0 {
        let (middle, inward) = (o.middle(), -o.plane.outward.normalize_or_zero());
        let around = speed * end.more.swirl.tan();
        let field = move |at: DVec3| {
            let turn = inward.cross(at - middle).normalize_or_zero();
            inward * speed + turn * around
        };
        return Condition::Velocity(Velocity::Field(Arc::new(field)), enters);
    }
    match end.passes {
        Passes::Speed(v) => Condition::Velocity(Velocity::Normal(v), enters),
        Passes::Volume(q) => {
            let share = o.area / closed.of_end(o.end).1;
            Condition::VolumeFlow(q * share, enters)
        }
        Passes::Mass(m) => {
            let share = o.area / closed.of_end(o.end).1;
            Condition::VolumeFlow(m / density_of(case, o) * share, enters)
        }
        Passes::Open(p) if end.more.even => Condition::MeanPressure(p, enters),
        Passes::Open(pressure) if end.more.loss > 0.0 => Condition::Grille {
            pressure,
            loss: end.more.loss,
            entering: enters,
        },
        Passes::Open(p) => Condition::OpenAir(p, enters),
    }
}

/// Eddies of 0.07 of the bore that waver by `stir` of the speed: how viscous
/// they make the fluid.
fn stirred(enters: Entering, stir: f64, speed: f64, o: &Shut, case: &FlowCase) -> Entering {
    /// `0.09^(1/4)`.
    const SHARE: f64 = 0.547_722_557_505_166_1;
    let own = case.fluid_of(o.fluid).fluid;
    let size = 0.07 * o.across;
    let energy = 1.5 * (stir * speed).powi(2);
    Entering {
        turbulence: stir,
        // rho k / (mu omega) with omega = sqrt(k) / (SHARE size).
        viscosity_ratio: own.density * energy.sqrt() * SHARE * size / own.viscosity,
        ..enters
    }
}

/// The sides of the box: the stream enters where it comes from and leaves where it
/// goes; nothing passes those along it.
pub(super) fn sides(s: &Stream) -> Vec<(Place, Condition)> {
    // Little swirls far away.
    let enters = Entering {
        temperature: s.temperature,
        turbulence: 0.01,
        viscosity_ratio: 1.0,
        ..Entering::default()
    };
    let fast = s.velocity.length();
    let mut out = Vec::new();
    for side in 0..6_u8 {
        let axis = DVec3::AXES[usize::from(side / 2)];
        let outward = if side % 2 == 0 { -axis } else { axis };
        let leaves = s.velocity.dot(outward);
        let condition = match s.ground {
            Some(g) if g.side == side => Condition::Wall(Wall {
                motion: if g.moves {
                    Motion::Sliding(s.velocity - outward * leaves)
                } else {
                    Motion::Still
                },
                ..Wall::default()
            }),
            _ if s.mirror == Some(side) => Condition::Symmetry,
            _ if fast == 0.0 => Condition::OpenAir(0.0, enters),
            _ if leaves < -1e-6 * fast => Condition::Velocity(Velocity::Vector(s.velocity), enters),
            _ if leaves > 1e-6 * fast => Condition::Pressure(0.0, enters),
            _ => Condition::Symmetry,
        };
        out.push((Place::Side(side), condition));
    }
    out
}
