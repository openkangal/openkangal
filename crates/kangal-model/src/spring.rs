// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Helix of several parts (docs/design/surface-options.md §24): the turns at
//! rest and at work of a spring, on a cylinder, a cone or a drawn profile.

use crate::body::{Detail, Failure};
use crate::gsd_curve::GsdHelix;
use glam::DVec3;
use kangal_kernel::bspline::BsplineCurve;
use kangal_kernel::gsd_wire::corner::ordered;
use kangal_kernel::gsd_wire::spring::{coil, rise, CoilPart};
use kangal_kernel::gsd_wire::GsdWireError;
use kangal_kernel::tol;
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};

/// Some turns of a Helix; the pitch goes over from `pitch` to `pitch_end` by a
/// smooth step.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HelixPart {
    /// Parameter `Part.<n>\Turns`.
    pub turns: f64,
    /// mm per turn; parameters `Part.<n>\Pitch` and `Part.<n>\EndPitch`.
    pub pitch: f64,
    pub pitch_end: f64,
}

/// Turns that lie on each other have the pitch of the wire and a little more.
pub const AT_REST: f64 = 1.01;

/// A pressure spring of a wire `wire` thick: a turn at rest at each end, soft
/// passages, and six turns of `pitch` between.
pub fn pressure_spring(wire: f64, pitch: f64) -> Vec<HelixPart> {
    let rest = AT_REST * wire;
    let part = |turns, pitch, pitch_end| HelixPart {
        turns,
        pitch,
        pitch_end,
    };
    vec![
        part(1.0, rest, rest),
        part(0.5, rest, pitch),
        part(6.0, pitch, pitch),
        part(0.5, pitch, rest),
        part(1.0, rest, rest),
    ]
}

fn parts(def: &GsdHelix) -> Vec<CoilPart> {
    let one = |p: &HelixPart| CoilPart {
        turns: p.turns,
        from: p.pitch,
        to: p.pitch_end,
    };
    def.coils.iter().map(one).collect()
}

/// The turns and the rise of the parts together.
pub fn whole(def: &GsdHelix) -> (f64, f64) {
    (def.coils.iter().map(|p| p.turns).sum(), rise(&parts(def)))
}

/// Places of a profile, by height above `o` along `d`: height, distance from
/// the axis, piece and parameter.
struct Profile<'a> {
    run: &'a [Piece],
    o: DVec3,
    d: DVec3,
    places: Vec<(f64, usize, f64)>,
}

/// Places each piece of a profile is looked at.
const LOOKS: usize = 64;

impl Profile<'_> {
    fn new(run: &[Piece], o: DVec3, d: DVec3) -> Result<Profile<'_>, Failure> {
        let mut places = Vec::new();
        for (k, (c, [a, b])) in run.iter().enumerate() {
            for i in usize::from(k > 0)..=LOOKS {
                let t = a + (b - a) * i as f64 / LOOKS as f64;
                places.push(((c.eval(t) - o).dot(d), k, t));
            }
        }
        if places.len() > 1 && places[0].0 > places[places.len() - 1].0 {
            places.reverse();
        }
        // Two radii at one height would leave the coil a choice.
        if places.windows(2).any(|w| w[1].0 - w[0].0 <= 0.0) {
            return Err("err_helix_profile".into());
        }
        Ok(Profile { run, o, d, places })
    }

    fn radius(&self, z: f64) -> Option<f64> {
        let (first, last) = (self.places.first()?, self.places.last()?);
        let slack = 100.0 * tol::LINEAR;
        if z < first.0 - slack || z > last.0 + slack {
            return None;
        }
        let k = (self.places.partition_point(|p| p.0 < z)).clamp(1, self.places.len() - 1);
        let (low, high) = (self.places[k - 1], self.places[k]);
        let (c, range) = &self.run[high.1.max(low.1)];
        // Where the pieces meet the parameter belongs to the neighbour.
        let piece = high.1.max(low.1);
        let own = |p: (f64, usize, f64)| match p.1 == piece {
            true => p.2,
            false => range[0],
        };
        let (mut a, mut b) = (own(low), own(high));
        for _ in 0..48 {
            let m = 0.5 * (a + b);
            if (c.eval(m) - self.o).dot(self.d) < z {
                a = m;
            } else {
                b = m;
            }
        }
        let p = c.eval(0.5 * (a + b)) - self.o;
        Some((p - self.d * p.dot(self.d)).length())
    }
}

/// The coil of the parts of `def` from `s` about the axis through `o` along
/// `d`; `profile` gives its distance from the axis at every height.
pub fn spring(
    def: &GsdHelix,
    s: DVec3,
    [o, d]: [DVec3; 2],
    profile: Option<&[Piece]>,
) -> Result<BsplineCurve, Failure> {
    let d = d.try_normalize().ok_or("err_gsd_helix_axis")?;
    let rel = s - o;
    let along = rel.dot(d);
    let radial = rel - d * along;
    let r0 = radial.length();
    if r0 <= tol::LINEAR {
        return Err("err_gsd_helix_on_axis".into());
    }
    let run = match profile {
        Some(p) => Some(ordered(p).map_err(|_| Failure::from("err_gsd_parallel_chain"))?),
        None => None,
    };
    let base = o + d * along;
    let drawn = match &run {
        Some(run) => Some(Profile::new(run, base, d)?),
        None => None,
    };
    if !(0.0..std::f64::consts::FRAC_PI_2).contains(&def.taper) {
        return Err("err_gsd_helix_taper".into());
    }
    let grow = def.taper.tan() * if def.inward { -1.0 } else { 1.0 };
    let radius = |z: f64| match &drawn {
        Some(p) => p.radius(z),
        None => Some(r0 + grow * z),
    };
    let x = radial / r0;
    let y = d.cross(x) * if def.clockwise { -1.0 } else { 1.0 };
    coil([base, d, x, y], def.start_angle, &parts(def), &radius).map_err(|e| match e {
        GsdWireError::BadValue("coil radius") if drawn.is_some() => {
            "err_helix_profile_short".into()
        }
        GsdWireError::BadValue("coil radius") => "err_gsd_helix_taper".into(),
        GsdWireError::BadValue(_) | GsdWireError::Empty => "err_helix_parts".into(),
        e => Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(e.to_string())),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::curve::{Curve, Line};

    #[test]
    fn a_coil_follows_a_profile_of_two_lines() {
        let line = |a: DVec3, b: DVec3| (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]);
        // From 10 out to 15 at half height and back, drawn from the top.
        let (low, mid, top) = (
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(15.0, 0.0, 20.0),
            DVec3::new(10.0, 0.0, 40.0),
        );
        let def = GsdHelix {
            coils: vec![HelixPart {
                turns: 8.0,
                pitch: 5.0,
                pitch_end: 5.0,
            }],
            ..GsdHelix::default()
        };
        assert_eq!(whole(&def), (8.0, 40.0));
        let axis = [DVec3::ZERO, DVec3::Z];
        let run = [line(top, mid), line(mid, low)];
        let c = spring(&def, low, axis, Some(&run)).unwrap();
        assert!(c.start().distance(low) < 1e-6);
        let quarter = c.closest(DVec3::new(12.5, 0.0, 10.0)).1;
        assert!(quarter.distance(DVec3::new(12.5, 0.0, 10.0)) < 1e-3);
        // Too short, and one that comes back down.
        assert!(spring(&def, low, axis, Some(&run[1..])).is_err());
        let back = [line(low, mid), line(mid, DVec3::new(20.0, 0.0, 10.0))];
        assert!(spring(&def, low, axis, Some(&back)).is_err());
    }
}
