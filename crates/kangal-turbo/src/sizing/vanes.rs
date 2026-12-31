// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standing vanes that take the swirl out of a flow: behind a fan, or in the
//! ring behind the bend of a radial stage.
//!
//! Dixon, Hall, *Fluid Mechanics and Thermodynamics of Turbomachinery*,
//! chapters 3 and 5: Carter's deviation and Lieblein's diffusion factor, as
//! for the rotor of [`super::fan`].

use super::fan::{deviation, diffusion_factor};
use super::{positive, Checks, Limit, SizingError, Triangle, Warning};
use std::f64::consts::PI;

/// Diffusion factor the solidity is made for, and the solidities allowed.
const DIFFUSION: f64 = 0.45;
const SOLIDITY: [f64; 2] = [0.8, 2.0];

#[derive(Clone, Debug, PartialEq)]
pub struct Vanes {
    pub count: u32,
    /// Vane angles at the front and the back from the axis, with the swirl:
    /// hub, half way, tip. The back leans over the axis, for the deviation.
    pub front: [f64; 3],
    pub back: [f64; 3],
    pub warnings: Vec<Warning>,
}

/// Vanes of this chord along the axis (m) for a flow of this swirl and
/// axial velocity at the radii of hub, half way and tip. Their number shares no
/// factor with the `blades` before them: no two meet a wake at once.
pub fn design(
    radii: [f64; 3],
    flow: [Triangle; 3],
    chord: f64,
    blades: u32,
) -> Result<Vanes, SizingError> {
    positive(chord, "chord")?;
    let [hub, mean, _] = radii;
    let spacing = |r: f64, count: f64| 2.0 * PI * r / count;
    let angle = flow[1].flow_angle();
    let around = chord / (0.5 * angle).cos();
    // What the diffusion factor asks for half way up.
    let spare = DIFFUSION - 1.0 + angle.cos();
    let wanted = match spare > 0.02 {
        true => angle.sin().abs() / (2.0 * spare),
        false => SOLIDITY[1],
    };
    let wanted = wanted.clamp(SOLIDITY[0], SOLIDITY[1]);
    let mut count = (wanted * 2.0 * PI * mean / around).ceil().clamp(3.0, 199.0) as u32;
    while common(count, blades.max(1)) > 1 {
        count += 1;
    }
    let number = f64::from(count);
    let at = |k: usize| {
        let turning = flow[k].flow_angle();
        deviation(turning, around / spacing(radii[k], number))
    };
    let back = [0, 1, 2].map(|k| -at(k));
    let mut checks = Checks::default();
    let still = Triangle {
        swirl: 0.0,
        ..flow[0]
    };
    // Vanes stand: what they meet is the absolute flow.
    let stands = |t: Triangle| Triangle {
        blade_speed: 0.0,
        ..t
    };
    let solidity = around / spacing(hub, number);
    let factor = diffusion_factor(&stands(flow[0]), &stands(still), solidity);
    checks.at_most(Limit::Diffusion, factor, 0.6);
    Ok(Vanes {
        count,
        front: flow.map(|t| t.flow_angle()),
        back,
        warnings: checks.0,
    })
}

/// The largest number that divides both.
fn common(a: u32, b: u32) -> u32 {
    match b {
        0 => a,
        _ => common(b, a % b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanes_meet_the_flow_and_send_it_along_the_axis() {
        let radii = [0.04, 0.07, 0.1];
        // A free vortex of 0.7 m2/s behind an axial flow of 12 m/s.
        let flow = radii.map(|r| Triangle {
            blade_speed: 300.0 * r,
            through: 12.0,
            swirl: 0.7 / r,
        });
        let v = design(radii, flow, 0.03, 9).unwrap();
        println!("{v:?}");
        for (r, front) in radii.into_iter().zip(v.front) {
            assert!((front.tan() - 0.7 / r / 12.0).abs() < 1e-12);
        }
        assert!(v.back.iter().all(|b| (-0.4..0.0).contains(b)));
        assert_eq!(common(v.count, 9), 1);
        // The flow turned by the deviation less than the vane ends at 0.
        let s = 0.03 / (0.5 * v.front[1]).cos() * f64::from(v.count) / (2.0 * PI * 0.07);
        let short = 0.25 / s.sqrt() * (v.front[1] - v.back[1]);
        assert!((v.back[1] + short).abs() < 1e-9);
    }

    #[test]
    fn a_flow_without_swirl_needs_no_turning() {
        let still = Triangle {
            blade_speed: 0.0,
            through: 10.0,
            swirl: 0.0,
        };
        let v = design([0.04, 0.07, 0.1], [still; 3], 0.03, 9).unwrap();
        assert_eq!(v.back.map(f64::abs), [0.0; 3]);
        assert!(v.warnings.is_empty());
    }
}
