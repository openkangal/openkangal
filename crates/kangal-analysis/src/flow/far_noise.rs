// SPDX-License-Identifier: AGPL-3.0-or-later
//! The noise that a small body in a slow stream sends far away, from the force on it (Curle
//! 1955): as loud as a force that swings in still air. No sound is computed in the room, and
//! what broad noise the cells and the model of the turbulence swallow is missing.

use super::course::Course;
use super::spectrum::Spectrum;
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// Pa, and W: what levels count from.
const QUIET: f64 = 2e-5;
const QUIET_POWER: f64 = 1e-12;
/// A body counts as small as long as this part of the wave is longer than it.
const SMALL: f64 = 0.1;

/// Who hears it, and what of the body was computed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    /// mm.
    pub at: DVec3,
    /// Speed of sound, m/s.
    pub sound: f64,
    /// Only a slice of a long body was computed.
    pub slice: Option<Slice>,
}

/// All in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    pub width: f64,
    /// Of the real body.
    pub long: f64,
    /// Eddies go alike over this width.
    pub alike: f64,
}

impl Slice {
    /// The square of the pressure over that of the slice: strips with nothing in common add
    /// their squares.
    fn louder(&self) -> f64 {
        let alike = self.alike.min(self.long);
        (alike / self.width).powi(2) * (self.long / alike)
    }

    fn is_sound(&self) -> bool {
        [self.width, self.long, self.alike]
            .iter()
            .all(|v| *v > 0.0 && v.is_finite())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    /// How far the listener is, m.
    pub far: f64,
    /// dB over 20 µPa: of all, and of the strongest tone alone.
    pub level: f64,
    pub tone: Option<[f64; 2]>,
    /// Of the power it gives off all around, dB over 1 pW.
    pub power: f64,
    /// Up to this frequency the body is small beside the wave, Hz.
    pub holds_to: f64,
}

/// The square of the pressure `r` m away over that of a force along the way there, at `f`.
fn carried(f: f64, sound: f64, r: f64) -> f64 {
    let far = TAU * f / (4.0 * PI * sound * r);
    let near = 1.0 / (4.0 * PI * r * r);
    far * far + near * near
}

/// `body`: its middle and its size, mm; `density`: of the fluid. `None`: the course is too
/// short, or the listener sits in the body.
pub(super) fn heard(
    course: &Course,
    to: &Listener,
    density: f64,
    (middle, size): (DVec3, f64),
) -> Option<Heard> {
    let way = to.at - middle;
    let r = way.length() * super::PER_MM;
    let sound = to.sound > 0.0 && to.sound.is_finite();
    if !sound || r <= size * super::PER_MM || to.slice.is_some_and(|s| !s.is_sound()) {
        return None;
    }
    let towards = way.normalize();
    let along = course.spectrum(|p| p.force.dot(towards))?;
    let louder = to.slice.map_or(1.0, |s| s.louder());
    let level = |square: f64| 10.0 * (louder * square / (QUIET * QUIET)).log10();
    // The lines next to 0 hold what creeps.
    let sum = |s: &Spectrum, of: &dyn Fn(f64) -> f64| -> f64 {
        let lines = s.density.iter().enumerate().skip(2);
        lines.map(|(i, g)| g * of(s.frequency(i))).sum::<f64>() * s.width
    };
    let mut rate = 0.0;
    for axis in DVec3::AXES {
        rate += sum(&course.spectrum(|p| p.force.dot(axis))?, &|f| {
            (TAU * f).powi(2)
        });
    }
    let power = louder * rate / (12.0 * PI * density * to.sound.powi(3));
    let tone = along.tone();
    let whole = level(sum(&along, &|f| carried(f, to.sound, r)));
    // Nothing swings.
    if !(whole.is_finite() && power > 0.0) {
        return None;
    }
    Some(Heard {
        far: r,
        level: whole,
        tone: tone.map(|t| {
            let square = t.strength.powi(2) * carried(t.frequency, to.sound, r);
            [t.frequency, level(square)]
        }),
        power: 10.0 * (power / QUIET_POWER).log10(),
        holds_to: SMALL * to.sound / (size * super::PER_MM),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::CoursePoint;

    /// 2 N at 200 Hz, 10 m along it: 0.0415945 Pa, 66.360 dB far away, and 1.776236e-3 W.
    #[test]
    fn a_force_that_swings_is_as_loud_as_by_hand() {
        let point = |i: u32| {
            let at = 1e-4 * f64::from(i);
            CoursePoint {
                at,
                force: DVec3::X * 2.0 * (TAU * 200.0 * at).sin(),
                ..CoursePoint::default()
            }
        };
        let course = Course {
            points: (0..40_000).map(point).collect(),
            ..Course::default()
        };
        let to = Listener {
            at: DVec3::X * 1e4,
            sound: 340.0,
            slice: None,
        };
        let own = heard(&course, &to, 1.2, (DVec3::ZERO, 50.0)).unwrap();
        // With the part near by, 1.00037 times as much.
        let known = 66.360 + 20.0 * 1.00037f64.log10();
        assert!((own.level - known).abs() < 0.02, "{own:?}");
        let [f, level] = own.tone.unwrap();
        assert!(
            (f - 200.0).abs() < 0.1 && (level - known).abs() < 0.03,
            "{own:?}"
        );
        let power = 10.0 * (1.776_236e-3f64 / 1e-12).log10();
        assert!((own.power - power).abs() < 0.02, "{own:?}");
        assert!((own.holds_to - 680.0).abs() < 1e-9);
        // Square to the force nothing is heard, halfway 3 dB less.
        let aside = |at: DVec3| Listener { at, ..to };
        let less = |at| heard(&course, &aside(at), 1.2, (DVec3::ZERO, 50.0));
        assert_eq!(less(DVec3::Y * 1e4), None);
        let half = less(DVec3::new(1.0, 1.0, 0.0).normalize() * 1e4).unwrap();
        assert!((own.level - half.level - 10.0 * 2.0f64.log10()).abs() < 1e-6);
        // A tenth of the body, alike over twice the slice: 4 times 5.
        let slice = Slice {
            width: 10.0,
            long: 100.0,
            alike: 20.0,
        };
        let long = Listener {
            slice: Some(slice),
            ..to
        };
        let more = heard(&course, &long, 1.2, (DVec3::ZERO, 50.0)).unwrap();
        assert!((more.level - own.level - 10.0 * 20.0f64.log10()).abs() < 1e-9);
        assert_eq!(heard(&course, &to, 1.2, (DVec3::X * 1e4, 50.0)), None);
    }
}
