// SPDX-License-Identifier: AGPL-3.0-or-later
//! An axial compressor of several stages, by a mean line with the axial velocity held
//! (docs/design/hub-to-tip.md, "Stages of an axial compressor").
//!
//! Every stage does the same work. The solidity of a row follows from the diffusion factor it
//! may have; the losses of the rows are the designer's, those of a shock are added.

use super::compressor::common_factor;
use super::shock::shock_loss;
use super::{positive, Checks, Gas, Limit, SizingError, Total, Warning};
use std::f64::consts::PI;

const MOST: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    pub gas: Gas,
    pub inlet: Total,
    pub mass_flow: f64,
    pub pressure_ratio: f64,
    /// rad/s
    pub speed: f64,
}

/// The radius that stays from stage to stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Held {
    Hub,
    /// The one with half the area on either side.
    #[default]
    Middle,
    Tip,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// Blade speed at the middle of the first stage, m/s.
    pub blade_speed: f64,
    /// Axial over blade speed.
    pub flow: f64,
    /// Work over the square of the blade speed, at most.
    pub loading: f64,
    /// The part of the rise in the rotor.
    pub reaction: f64,
    /// Efficiency of a small step.
    pub small_step: f64,
    pub diffusion: f64,
    /// Total pressure lost in the rotor and the stator over what the speed in front brings.
    pub losses: [f64; 2],
    /// How far the back of a blade turns up to the shock, rad.
    pub shock_turning: f64,
    /// Height of a blade over its chord.
    pub aspect: f64,
    pub held: Held,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            blade_speed: 320.0,
            flow: 0.5,
            loading: 0.35,
            reaction: 0.5,
            small_step: 0.89,
            diffusion: 0.45,
            losses: [0.03; 2],
            shock_turning: 8f64.to_radians(),
            aspect: 1.5,
            held: Held::Middle,
        }
    }
}

/// The angles of the flow at the middle, rad: before and behind the rotor as it sees them, and
/// before the rotor and behind it as seen from outside.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Angles {
    pub rotor: [f64; 2],
    pub outside: [f64; 2],
}

impl Angles {
    pub fn of(flow: f64, loading: f64, reaction: f64) -> Angles {
        let half = 0.5 * loading;
        Angles {
            rotor: [reaction + half, reaction - half].map(|v| (v / flow).atan()),
            outside: [1.0 - reaction - half, 1.0 - reaction + half].map(|v| (v / flow).atan()),
        }
    }
}

/// Chord over distance that gives a row turning the flow from `a` to `b` this diffusion factor;
/// `None`: it slows the flow by more than any number of blades can.
pub fn solidity(a: f64, b: f64, diffusion: f64) -> Option<f64> {
    let spare = diffusion - 1.0 + a.cos() / b.cos();
    (spare > 0.0).then(|| (a.tan() - b.tan()) * a.cos() / (2.0 * spare))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    pub solidity: f64,
    pub chord: f64,
    pub blades: u32,
}

impl Row {
    /// So many blades whose chords together are `around` long.
    fn of(solidity: f64, around: f64, blades: u32) -> Row {
        Row {
            solidity,
            chord: around / f64::from(blades),
            blades,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    /// Before the rotor.
    pub hub_diameter: f64,
    pub tip_diameter: f64,
    pub angles: Angles,
    pub loading: f64,
    /// Speed behind the rotor over that before it, as it sees both.
    pub slows: f64,
    /// Mach number before the rotor at its tip, as it sees it.
    pub mach: f64,
    pub rotor: Row,
    pub stator: Row,
    /// From the losses of its rows.
    pub efficiency: f64,
    pub behind: Total,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Compressor {
    pub stages: Vec<Stage>,
    pub through: f64,
    pub efficiency: f64,
    pub power: f64,
    pub outlet: Total,
    pub warnings: Vec<Warning>,
}

/// Efficiency of a stage whose rows lose these parts.
pub fn stage_efficiency(a: &Angles, flow: f64, loading: f64, [rotor, stator]: [f64; 2]) -> f64 {
    let lost = rotor / a.rotor[0].cos().powi(2) + stator / a.outside[1].cos().powi(2);
    1.0 - flow * flow * lost / (2.0 * loading)
}

/// Radii of the hub, the middle and the tip around an area.
fn ring(area: f64, held: Held, at: f64) -> Option<[f64; 3]> {
    let half = area / (2.0 * PI);
    let square = match held {
        Held::Hub => at * at + half,
        Held::Middle => at * at,
        Held::Tip => at * at - half,
    };
    let hub = square - half;
    (hub > 0.0).then(|| [hub, square, square + half].map(f64::sqrt))
}

pub fn design(duty: &Duty, choice: &Choice) -> Result<Compressor, SizingError> {
    let Duty { gas, inlet, .. } = *duty;
    positive(gas.cp, "heat capacity")?;
    positive(gas.gamma - 1.0, "ratio of the heat capacities")?;
    positive(inlet.t, "temperature")?;
    positive(inlet.p, "pressure")?;
    let flow = positive(duty.mass_flow, "flow")?;
    let speed = positive(duty.speed, "speed")?;
    let top = positive(choice.blade_speed, "blade speed")?;
    let ratio = 1.0 + positive(duty.pressure_ratio - 1.0, "pressure ratio")?;
    let ranges = [
        (choice.flow, 0.2, 1.2, "flow coefficient"),
        (choice.loading, 0.05, 0.8, "loading"),
        (choice.reaction, 0.0, 1.0, "reaction"),
        (choice.small_step, 0.4, 1.0, "efficiency"),
        (choice.diffusion, 0.1, 0.7, "diffusion factor"),
        (choice.losses[0], 0.0, 0.5, "loss of the rotor"),
        (choice.losses[1], 0.0, 0.5, "loss of the stator"),
        (choice.aspect, 0.3, 6.0, "height over chord"),
    ];
    for (v, low, high, name) in ranges {
        if !(low..=high).contains(&v) {
            return Err(SizingError::BadInput(name));
        }
    }
    let small = gas.exponent() / choice.small_step;
    let behind = inlet.t * ratio.powf(small);
    let whole = gas.cp * (behind - inlet.t);
    let count = (whole / (choice.loading * top * top)).ceil().max(1.0);
    if !count.is_finite() || count > MOST as f64 {
        return Err(SizingError::BadInput("pressure ratio"));
    }
    let work = whole / count;
    let through = choice.flow * top;
    // The middle of the first stage runs at the blade speed asked for.
    let first = {
        let angles = Angles::of(choice.flow, work / (top * top), choice.reaction);
        let area = area(&gas, inlet, flow, through, angles.outside[0])?;
        let middle = top / speed;
        let all = ring(area, Held::Middle, middle).ok_or(SizingError::BadInput("speed"))?;
        match choice.held {
            Held::Hub => all[0],
            Held::Middle => middle,
            Held::Tip => all[2],
        }
    };
    let mut checks = Checks::default();
    let mut stages = Vec::new();
    let mut now = inlet;
    for _ in 0..count as usize {
        // Its middle hangs on its area, and that a little on the whirl before it.
        let mut middle = top / speed;
        let mut found = None;
        for _ in 0..60 {
            let u = speed * middle;
            let angles = Angles::of(through / u, work / (u * u), choice.reaction);
            let area = area(&gas, now, flow, through, angles.outside[0])?;
            let radii = ring(area, choice.held, first).ok_or(SizingError::Choked)?;
            let off = (radii[1] - middle).abs();
            middle = radii[1];
            found = Some((radii, angles, u));
            if off < 1e-13 {
                break;
            }
        }
        let ([hub, _, tip], angles, u) = found.ok_or(SizingError::NoWork)?;
        let loading = work / (u * u);
        let whirl = through * angles.outside[0].tan();
        let (t, ..) = gas
            .state(now, through.hypot(whirl))
            .ok_or(SizingError::Choked)?;
        let sound = gas.sound(t);
        let own = through / angles.rotor[0].cos() / sound;
        // The whirl before it falls with the radius.
        let at_tip = through.hypot(speed * tip - whirl * middle / tip) / sound;
        let shock = shock_loss(own, choice.shock_turning, gas.gamma);
        let losses = [choice.losses[0] + shock, choice.losses[1]];
        let height = tip - hub;
        let row = |[a, b]: [f64; 2]| -> Result<Row, SizingError> {
            let wanted = solidity(a, b, choice.diffusion).ok_or(SizingError::NoWork)?;
            let chord = height / choice.aspect;
            let around = wanted * 2.0 * PI * middle;
            Ok(Row::of(
                wanted,
                around,
                (around / chord).ceil().max(3.0) as u32,
            ))
        };
        let rotor = row(angles.rotor)?;
        let mut stator = row([angles.outside[1], angles.outside[0]])?;
        // With a common factor several blades would meet at once, at a reaction of a
        // half all of them. The chord follows, so that the solidity stays.
        while common_factor(stator.blades, rotor.blades) {
            let around = stator.chord * f64::from(stator.blades);
            stator = Row::of(stator.solidity, around, stator.blades + 1);
        }
        let slows = angles.rotor[0].cos() / angles.rotor[1].cos();
        checks.at_most(Limit::Slowing, 1.0 / slows, 1.0 / 0.72);
        checks.at_most(Limit::Loading, loading, 0.4);
        checks.at_most(Limit::InletMach, at_tip, 1.5);
        let warmer = now.t + work / gas.cp;
        let after = Total {
            t: warmer,
            p: now.p * (warmer / now.t).powf(1.0 / small),
        };
        stages.push(Stage {
            hub_diameter: 2.0 * hub,
            tip_diameter: 2.0 * tip,
            angles,
            loading,
            slows,
            mach: at_tip,
            rotor,
            stator,
            efficiency: stage_efficiency(&angles, through / u, loading, losses),
            behind: after,
        });
        now = after;
    }
    let mut warnings: Vec<Warning> = Vec::new();
    for w in checks.0 {
        if !warnings.iter().any(|o| o.limit == w.limit) {
            warnings.push(w);
        }
    }
    Ok(Compressor {
        stages,
        through,
        efficiency: (ratio.powf(gas.exponent()) - 1.0) / (behind / inlet.t - 1.0),
        power: flow * whole,
        outlet: now,
        warnings,
    })
}

/// The ring that carries the flow with this axial velocity and this angle of its whirl.
fn area(gas: &Gas, total: Total, flow: f64, through: f64, a: f64) -> Result<f64, SizingError> {
    let speed = through / a.cos();
    let (t, _, density) = gas.state(total, speed).ok_or(SizingError::Choked)?;
    if through >= gas.sound(t) {
        return Err(SizingError::Choked);
    }
    Ok(flow / (density * through))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIR: Gas = Gas {
        cp: 1004.7,
        gamma: 1.4,
    };

    #[test]
    fn a_stage_has_the_angles_worked_out_by_hand() {
        let a = Angles::of(0.5, 0.35, 0.5);
        let [b1, b2] = a.rotor.map(f64::to_degrees);
        assert!((b1 - 53.4711).abs() < 1e-4 && (b2 - 33.0239).abs() < 1e-4);
        assert!((a.outside[1] - a.rotor[0]).abs() < 1e-12);
        assert!((a.rotor[0].cos() / a.rotor[1].cos() - 0.709_920).abs() < 1e-6);
        let s = solidity(a.rotor[0], a.rotor[1], 0.45).unwrap();
        assert!((s - 1.302_715).abs() < 1e-6, "{s}");
        let e = stage_efficiency(&a, 0.5, 0.35, [0.03; 2]);
        assert!((e - 0.939_518).abs() < 1e-6, "{e}");
        let hard = Angles::of(0.5, 0.45, 0.5);
        let s = solidity(hard.rotor[0], hard.rotor[1], 0.45).unwrap();
        assert!((s - 2.6086).abs() < 1e-4, "{s}");
    }

    #[test]
    fn a_ratio_of_six_needs_seven_stages() {
        let duty = Duty {
            gas: AIR,
            inlet: Total {
                t: 288.15,
                p: 101_325.0,
            },
            mass_flow: 20.0,
            pressure_ratio: 6.0,
            speed: 1200.0,
        };
        for held in [Held::Hub, Held::Middle, Held::Tip] {
            let choice = Choice {
                held,
                ..Choice::default()
            };
            let c = design(&duty, &choice).unwrap();
            assert_eq!(c.stages.len(), 7);
            assert!((c.outlet.t - 512.184).abs() < 1e-3, "{}", c.outlet.t);
            assert!((c.outlet.p / duty.inlet.p - 6.0).abs() < 1e-9);
            assert!((c.efficiency - 0.859_829).abs() < 1e-6);
            // Each ring lets the flow through, and one diameter stays.
            let same = |of: fn(&Stage) -> f64| {
                let first = of(&c.stages[0]);
                c.stages.iter().all(|s| (of(s) / first - 1.0).abs() < 1e-9)
            };
            match held {
                Held::Hub => assert!(same(|s| s.hub_diameter)),
                Held::Tip => assert!(same(|s| s.tip_diameter)),
                Held::Middle => {
                    assert!(same(|s| s.hub_diameter.powi(2) + s.tip_diameter.powi(2)));
                }
            }
            // As many at a reaction of a half, but for the common factor.
            for s in &c.stages {
                let (rotor, stator) = (s.rotor, s.stator);
                assert_eq!(stator.blades, rotor.blades + 1);
                let chords = |r: Row| r.chord * f64::from(r.blades);
                assert!((chords(stator) / chords(rotor) - 1.0).abs() < 1e-9);
            }
            let heights = c.stages.windows(2);
            assert!(heights
                .map(|w| w.iter().map(|s| s.tip_diameter - s.hub_diameter))
                .all(|mut h| h.next() > h.next()));
        }
    }

    /// NASA stage 37 at its best: 2.056 at 0.876 for the rotor. The rise of the temperature is
    /// 0.26104 of that in front, whichever way it is told.
    #[test]
    fn the_rise_of_a_measured_stage() {
        for (ratio, efficiency, rise) in [(2.056f64, 0.876, 0.261_04), (2.0, 0.840, 0.260_73)] {
            let own = (ratio.powf(AIR.exponent()) - 1.0) / efficiency;
            assert!((own - rise).abs() < 1e-5, "{own}");
        }
        // Its work over the square of the tip speed of 455 m/s.
        assert!((1004.7 * 288.15 * 0.261_04 / 455f64.powi(2) - 0.365).abs() < 1e-3);
    }
}
