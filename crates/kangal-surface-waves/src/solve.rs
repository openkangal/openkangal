// SPDX-License-Identifier: AGPL-3.0-or-later
//! The currents small antennas make on a body, and what they tell.

use crate::element::square;
use crate::equation::{matrix, pushed};
use crate::{Around, Ground, Skin, SkinError, SmallAntenna, MOST_EDGES, TOO_FINE};
use faer::c64;
use kangal_field::vec3::V3;
use kangal_linsolve::DenseLu;
use kangal_waves::C3;

/// A place where the field inside a body is looked at, so many at most.
const PLACES: usize = 12;

/// A skin at one frequency.
#[derive(Clone, Copy, Debug)]
pub struct Case<'a> {
    pub skin: &'a Skin,
    /// 1/mm.
    pub wave_number: f64,
    pub ground: Option<Ground>,
    /// How much of the electric equation is in the mean of both: 1 is that one alone,
    /// which an open skin needs and which fails at the resonances inside a closed one.
    pub electric: f64,
}

impl<'a> Case<'a> {
    pub fn of(
        skin: &'a Skin,
        wave_number: f64,
        ground: Option<Ground>,
    ) -> Result<Case<'a>, SkinError> {
        if !(wave_number > 0.0 && wave_number.is_finite()) {
            return Err(SkinError::BadValue("the frequency".into()));
        }
        if skin.edges > MOST_EDGES {
            return Err(SkinError::TooMany(skin.edges));
        }
        let per_wave = skin.per_wave(wave_number);
        if per_wave > TOO_FINE {
            return Err(SkinError::TooFine(per_wave));
        }
        if let Some(ground) = &ground {
            let mut corners = skin.triangles.iter().flat_map(|t| t.corners);
            if !corners.all(|c| ground.above(c) > 0.0) {
                let what = "a body that touches the ground or stands in it";
                return Err(SkinError::BadValue(what.into()));
            }
        }
        Ok(Case {
            skin,
            wave_number,
            ground,
            electric: if skin.closed { 0.5 } else { 1.0 },
        })
    }

    fn takes(&self, a: &SmallAntenna) -> Result<(), SkinError> {
        let refused = |what: &str| Err(SkinError::BadValue(what.into()));
        if self.skin.holds(a.at) {
            return refused("an antenna inside a body");
        }
        if self.ground.is_some_and(|g| g.above(a.at) <= 0.0) {
            return refused("an antenna on the ground or below it");
        }
        let (far, edge) = self.skin.nearest(a.at);
        if far < 0.5 * edge {
            return refused("an antenna nearer to the skin than half an edge of its triangles");
        }
        Ok(())
    }
}

/// What each of `antennas`, with 1 A mm and the others silent, makes flow.
pub fn currents(
    case: &Case,
    antennas: &[SmallAntenna],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Around>, SkinError> {
    antennas.iter().try_for_each(|a| case.takes(a))?;
    let factored = DenseLu::factor(matrix(case, stopped)?, case.skin.edges, stopped)?;
    let mut out = Vec::with_capacity(antennas.len());
    for a in antennas {
        if stopped() {
            return Err(SkinError::Stopped);
        }
        let around = Around::alone(case.wave_number, case.ground, a);
        let mut x = pushed(case, |p| around.field(p));
        factored.solve(&mut x)?;
        if x.iter().any(|v| !v.is_finite()) {
            return Err(SkinError::Solve("the currents are no numbers".into()));
        }
        out.push(around.with(case.skin, &x));
    }
    Ok(out)
}

/// How much of the field of the antenna is left inside a closed body, where there is
/// none in truth: the error of the currents. `None`: there is no place well inside.
pub fn held_out(skin: &Skin, whole: &Around, alone: &Around) -> Option<f64> {
    let places = skin.inner_places(PLACES);
    let most = |of: &Around| {
        let sizes = places.iter().map(|p| square(of.field(*p).0).sqrt());
        sizes.fold(0.0, kangal_field::larger)
    };
    (!places.is_empty()).then(|| most(whole) / most(alone))
}

/// The share of the power sent by one antenna that a second one takes in at the best,
/// with both matched, for a pair that hears little of each other. `field`: of the
/// first at the second; `sent`: the power of each, all with 1 A mm.
pub fn heard(field: C3, way: V3, sent: [f64; 2]) -> f64 {
    let along: c64 = field[0] * way[0] + field[1] * way[1] + field[2] * way[2];
    along.norm_sqr() / (16.0 * sent[0] * sent[1])
}
