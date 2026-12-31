// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sink of flat plates on a foot (docs/design/cooling-items.md, "Sinks
//! blown through", "Sinks in still air").

/// What passes the fins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// kg/m³.
    pub density: f64,
    /// Pa·s.
    pub viscosity: f64,
    /// W/(m·K).
    pub conductivity: f64,
    /// J/(kg·K).
    pub capacity: f64,
}

impl Air {
    /// m²/s.
    fn thinness(&self) -> f64 {
        self.viscosity / self.density
    }

    fn prandtl(&self) -> f64 {
        self.viscosity * self.capacity / self.conductivity
    }
}

/// Even plates that stand on a foot. Air passes only the gaps between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fins {
    /// Two or more.
    pub count: f64,
    pub height: f64,
    pub thickness: f64,
    pub gap: f64,
    /// Along the air.
    pub length: f64,
    /// W/(m·K).
    pub conductivity: f64,
}

/// Blown fins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blown {
    /// K/W from the foot to the air as it enters.
    pub resistance: f64,
    /// Pa, with the way in and out.
    pub loss: f64,
    /// m/s, the mean in the gaps.
    pub speed: f64,
    /// By twice the gap.
    pub reynolds: f64,
    /// Length over twice the gap and the Reynolds number.
    pub reach: f64,
    pub nusselt: f64,
    /// W/(m²·K).
    pub film: f64,
    /// Of the heat a fin as warm as the foot would give off.
    pub share: f64,
}

/// Fins in still air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Still {
    /// K/W from the foot to the air.
    pub resistance: f64,
    pub film: f64,
    pub share: f64,
}

/// The formulas were compared with the computed flow in this range of
/// [`Blown::reach`], and hold while the flow is not turbulent.
const REACH: [f64; 2] = [3e-4, 0.15];
const TURBULENT: f64 = 2300.0;
/// So far a plate in still air has an even stream (Rayleigh number by its
/// height).
const EVEN_STREAM: f64 = 1e9;
const GRAVITY: f64 = 9.81;

impl Blown {
    /// Why the formulas do not hold; `None`: they do.
    pub fn outside(&self) -> Option<String> {
        let is_even = self.reynolds < TURBULENT;
        if !is_even {
            return Some(format!(
                "the air between the fins is turbulent (Reynolds number {:.0}, known below \
                 {TURBULENT:.0})",
                self.reynolds
            ));
        }
        let [least, most] = REACH;
        let known = self.reach > least && self.reach < most;
        (!known).then(|| {
            format!(
                "the fins are too short or too long for this flow: their length over twice the \
                 gap and the Reynolds number is {:.2e}, known from {least:.0e} to {most}",
                self.reach
            )
        })
    }
}

impl Fins {
    fn gaps(&self) -> f64 {
        self.count - 1.0
    }

    /// Of the whole foot, m.
    pub fn width(&self) -> f64 {
        self.count * self.thickness + self.gaps() * self.gap
    }

    /// The part of a fin that counts, under `film` on both sides.
    fn share(&self, film: f64) -> f64 {
        let m = (2.0 * film / (self.conductivity * self.thickness)).sqrt() * self.height;
        match m > 1e-6 {
            true => m.tanh() / m,
            false => 1.0,
        }
    }

    /// What gives off heat, m²: the foot between the fins, and their sides
    /// inside.
    fn area(&self, share: f64) -> f64 {
        self.gaps() * self.length * (self.gap + 2.0 * self.height * share)
    }

    /// With `flow` m³/s through the gaps, a lid over the tips. Look at
    /// [`Blown::outside`] before it is used.
    pub fn blown(&self, flow: f64, air: &Air) -> Blown {
        let wide = 2.0 * self.gap;
        let speed = flow / (self.gaps() * self.gap * self.height);
        let reynolds = speed * wide / air.thinness();
        let reach = self.length / (wide * reynolds);
        let nusselt = 7.541f64.hypot(0.64 / reach.sqrt());
        let film = nusselt * air.conductivity / wide;
        let share = self.share(film);
        let carries = air.density * flow * air.capacity;
        let taken = 1.0 - (-film * self.area(share) / carries).exp();
        let friction = (24f64.powf(2.5) + (3.48 / reach.sqrt()).powf(2.5)).powf(0.4);
        let open = self.gap / (self.gap + self.thickness);
        let ends = 0.4 * (1.0 - open * open) + 0.4 + (1.0 - open).powi(2) - 0.4 * open;
        Blown {
            resistance: 1.0 / (carries * taken),
            loss: (ends + 4.0 * friction * reach) * 0.5 * air.density * speed * speed,
            speed,
            reynolds,
            reach,
            nusselt,
            film,
            share,
        }
    }

    /// Standing upright, open above and below, with the foot at `foot` K in
    /// air of `around` K; `air` is that of the mean of both. Its radiation is
    /// not in it. `None`: the foot is not warmer than the air, or the fins are
    /// so high that the air tumbles.
    pub fn in_still_air(&self, foot: f64, around: f64, air: &Air) -> Option<Still> {
        let rayleigh = |size: f64| rayleigh(size, foot, around, air);
        let is_even = foot > around && rayleigh(self.length) <= EVEN_STREAM;
        if !is_even {
            return None;
        }
        let film = still_nusselt(rayleigh(self.gap) * self.gap / self.length) * air.conductivity
            / self.gap;
        let share = self.share(film);
        Some(Still {
            resistance: 1.0 / (film * self.area(share)),
            film,
            share,
        })
    }
}

fn rayleigh(size: f64, foot: f64, around: f64, air: &Air) -> f64 {
    let thin = air.thinness();
    let pull = GRAVITY * (foot - around) / (0.5 * (foot + around));
    pull * size.powi(3) / (thin * thin) * air.prandtl()
}

/// By the Rayleigh number of the gap times gap over height.
fn still_nusselt(r: f64) -> f64 {
    (576.0 / (r * r) + 2.873 / r.sqrt()).powf(-0.5)
}

/// The gap between plates `high` m high with which a foot of a given width
/// gives off most heat in still air, m.
pub fn best_gap(high: f64, foot: f64, around: f64, air: &Air) -> f64 {
    // Where the heat, `Nu / gap`, is largest.
    2.7155 * high / rayleigh(high, foot, around, air).powf(0.25)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{near, Fan};

    const AIR: Air = Air {
        density: 1.16,
        viscosity: 1.16 * 1.6e-5,
        conductivity: 0.026,
        capacity: 1007.0,
    };
    const FINS: Fins = Fins {
        count: 16.0,
        height: 0.025,
        thickness: 0.001,
        gap: 0.003,
        length: 0.08,
        conductivity: 200.0,
    };

    #[test]
    fn a_blown_sink() {
        for (flow, resistance, loss) in [
            (0.002, 0.69083, 5.3220),
            (0.004, 0.51364, 14.1350),
            (0.006, 0.43973, 25.9900),
        ] {
            let b = FINS.blown(flow, &AIR);
            near(b.resistance, resistance, 2e-5);
            near(b.loss, loss, 2e-5);
            assert_eq!(b.outside(), None);
        }
        let b = FINS.blown(0.004, &AIR);
        near(b.speed, 3.5556, 2e-5);
        near(b.reynolds, 1333.3, 1e-4);
        near(b.reach, 0.01, 1e-9);
        near(b.nusselt, 9.8907, 1e-5);
        near(b.film, 42.860, 2e-5);
        near(b.share, 0.91934, 1e-5);
        assert!(FINS.blown(0.008, &AIR).outside().is_some());
        assert!(FINS.blown(0.0001, &AIR).outside().is_some());
    }

    #[test]
    fn a_fan_on_the_sink() {
        let fan = Fan::new(vec![
            [0.0, 40.0],
            [0.004, 32.0],
            [0.008, 20.0],
            [0.012, 0.0],
        ]);
        let fan = fan.unwrap();
        // The loss of no flow at all is no number.
        let loss = |flow: f64| match flow > 0.0 {
            true => FINS.blown(flow, &AIR).loss,
            false => 0.0,
        };
        let flow = fan.meets(loss).unwrap();
        let b = FINS.blown(flow, &AIR);
        near(flow, 6.0010e-3, 2e-5);
        near(b.loss, 25.9969, 2e-5);
        near(b.resistance, 0.43970, 2e-5);
    }

    /// Air with a kinematic viscosity of 1.82e-5 m²/s and Pr 0.709.
    fn warm_air() -> Air {
        let (density, conductivity) = (1.08, 0.0279);
        let viscosity = 1.82e-5 * density;
        Air {
            density,
            viscosity,
            conductivity,
            capacity: 0.709 * conductivity / viscosity,
        }
    }

    #[test]
    fn the_best_gap_in_still_air() {
        let (hot, room) = (353.0, 298.0);
        let air = warm_air();
        near(rayleigh(0.18, hot, room, &air), 2.0692e7, 1e-4);
        let gap = best_gap(0.18, hot, room, &air);
        near(gap, 7.247e-3, 2e-4);
        let fins = Fins {
            gap,
            length: 0.18,
            ..FINS
        };
        let still = fins.in_still_air(hot, room, &air).unwrap();
        near(still.film, 5.036, 2e-4);
        near(still_nusselt(54.376), 1.3081, 5e-5);
        assert!(fins.in_still_air(room, room, &air).is_none());
        // No other gap gives more for a foot of the same width.
        let heat = |gap: f64| {
            let r = rayleigh(gap, hot, room, &air) * gap / 0.18;
            still_nusselt(r) / (gap * gap)
        };
        assert!(heat(gap) > heat(0.98 * gap) && heat(gap) > heat(1.02 * gap));
    }

    /// Wide apart each side is a plate by itself, `0.59 Ra^(1/4)`; close
    /// together the gap is full of moving air, `Ra s / L / 24`.
    #[test]
    fn both_ends_of_the_rule() {
        near(still_nusselt(1e8), 0.59 * 1e8f64.powf(0.25), 2e-4);
        near(still_nusselt(0.01), 0.01 / 24.0, 1e-4);
    }
}
