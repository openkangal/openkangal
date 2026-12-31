// SPDX-License-Identifier: AGPL-3.0-or-later
//! Outlets fed from one room: all lose the same pressure, and together they pass
//! what is fed.

use crate::root::meet;
use crate::{positive, Bore, DieError, Loss};
use kangal_flow::Shear;

/// A channel from the room to the outside, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    pub bore: Bore,
    pub long: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shares {
    /// MPa, of the room over the outside.
    pub pressure: f64,
    /// Of each channel.
    pub each: Vec<Loss>,
}

pub fn share(law: &Shear, channels: &[Channel], flow: f64) -> Result<Shares, DieError> {
    let first = channels.first().ok_or(DieError::Value("a list of none"))?;
    positive(flow, "the flow")?;
    for c in channels {
        c.bore.check()?;
        positive(c.long, "the length")?;
    }
    let under = |pressure: f64| -> Result<Vec<Loss>, DieError> {
        (channels.iter())
            .map(|c| c.bore.under(law, pressure / c.long))
            .collect()
    };
    let rate = first.bore.plain_rate(flow / channels.len() as f64);
    let guess = first.long * law.viscosity(rate) * rate / first.bore.area().sqrt();
    let pressure = meet("the pressure of the outlets", flow, guess, |p| {
        Ok(under(p)?.iter().map(|l| l.flow).sum())
    })?;
    Ok(Shares {
        pressure,
        each: under(pressure)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn law(exponent: f64) -> Shear {
        Shear::Power {
            yields: 0.0,
            factor: 0.02,
            exponent,
            most: f64::INFINITY,
        }
    }

    fn round(radius: f64, long: f64) -> Channel {
        Channel {
            bore: Bore::Round {
                across: 2.0 * radius,
            },
            long,
        }
    }

    #[test]
    fn three_outlets_share_as_the_formula_says() {
        let all = [round(1.0, 10.0), round(1.5, 20.0), round(2.0, 20.0)];
        let own = share(&law(0.4), &all, 3000.0).unwrap();
        assert!((own.pressure - 4.779_144).abs() < 1e-5, "{own:?}");
        for (l, part) in own.each.iter().zip([0.093_949, 0.154_461, 0.751_590]) {
            assert!((l.flow / 3000.0 - part).abs() < 1e-6, "{l:?} {part}");
        }
        let plain = share(&law(1.0), &all, 3000.0).unwrap();
        for (l, part) in plain.each.iter().zip([0.086_721, 0.219_512, 0.693_767]) {
            assert!((l.flow / 3000.0 - part).abs() < 1e-6, "{l:?} {part}");
        }
    }

    /// Unlike bores leave with one speed when their lengths go as `R^(1 + n)`.
    #[test]
    fn longer_wide_bores_leave_as_fast() {
        let all = [
            round(1.0, 7.578_583),
            round(1.5, 13.369_518),
            round(2.0, 20.0),
        ];
        let own = share(&law(0.4), &all, 3000.0).unwrap();
        let speed = |i: usize| own.each[i].flow / all[i].bore.area();
        for i in 0..2 {
            assert!((speed(i) / speed(2) - 1.0).abs() < 1e-6, "{own:?}");
        }
        assert!(share(&law(0.4), &[], 3000.0).is_err());
    }
}
