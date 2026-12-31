// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long a rolling bearing lives and what it can carry
//! (docs/design/bearings.md, "Life"): the theory of Lundberg and Palmgren, on
//! which ISO 281 rests, with the force on every ball as in ISO/TS 16281.

use crate::error::{check, positive};
use crate::{per_minute, BearingError, Kind, Rolling, State};

/// The pressure under which a race keeps a dent of a ten-thousandth of the
/// diameter of the ball or roller, MPa (ISO 76).
const DENT_OF_BALL: f64 = 4200.0;
const DENT_OF_ROLLER: f64 = 4000.0;
/// What the steel of today carries beyond the theory of 1947.
const BALLS_TODAY: f64 = 1.3;
const ROLLERS_TODAY: f64 = 1.1;
/// Rollers never carry evenly over their length.
const UNEVEN: f64 = 0.83;

/// How the ratings and the life of a kind go with force and geometry.
struct Law {
    /// The life falls with this power of the force.
    power: f64,
    /// The scatter of the lives (Weibull).
    scatter: f64,
    /// The power by which makers and the standard reckon with one force for
    /// the whole bearing.
    usual: f64,
}

const BALLS: Law = Law {
    power: 3.0,
    scatter: 10.0 / 9.0,
    usual: 3.0,
};
const ROLLERS: Law = Law {
    power: 4.0,
    scatter: 9.0 / 8.0,
    usual: 10.0 / 3.0,
};

/// The basic life at a state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Life {
    /// Millions of turns nine of ten bearings reach.
    pub turns: f64,
    /// The same in hours; none at rest.
    pub hours: Option<f64>,
    /// The even radial force with the same life, N.
    pub equivalent: f64,
}

/// The parts lubrication, dirt and the wanted reliability have in the life.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modified {
    /// The viscosity of the oil over that which is enough.
    pub film: f64,
    /// The factor on the basic life for oil and dirt.
    pub factor: f64,
    /// Millions of turns.
    pub turns: f64,
    pub hours: Option<f64>,
}

/// The parts of the bearings that are to reach the life, and the factor on it.
pub const RELIABILITIES: [(f64, f64); 6] = [
    (0.90, 1.0),
    (0.95, 0.64),
    (0.96, 0.55),
    (0.97, 0.47),
    (0.98, 0.37),
    (0.99, 0.25),
];

/// The factor on the life for a reliability; straight between those of the
/// table, whose ends are its limits.
pub fn for_reliability(wanted: f64) -> f64 {
    let pair = RELIABILITIES.windows(2).find(|w| wanted < w[1].0);
    let Some([a, b]) = pair.map(|w| [w[0], w[1]]) else {
        return RELIABILITIES[RELIABILITIES.len() - 1].1;
    };
    let part = ((wanted - a.0) / (b.0 - a.0)).max(0.0);
    a.1 + part * (b.1 - a.1)
}

impl Rolling {
    fn law(&self) -> &'static Law {
        match self.kind {
            Kind::Balls { .. } => &BALLS,
            Kind::Rollers { .. } | Kind::Cones { .. } => &ROLLERS,
        }
    }

    /// The force of a ball or roller each race carries for a million turns,
    /// by the theory of 1947, N.
    fn races(&self) -> [f64; 2] {
        let (g, d) = (self.share(), self.diameter);
        let (count, own) = (self.count as f64, d / self.circle);
        std::array::from_fn(|i| {
            let g = if i == 0 { g } else { -g };
            match self.kind {
                Kind::Balls { grooves, .. } => {
                    let f = 2.0 * grooves[i];
                    98.1 * (f / (f - 1.0)).powf(0.41) * (1.0 - g).powf(1.39) / (1.0 + g).cbrt()
                        * own.powf(0.3)
                        * d.powf(1.8)
                        / count.cbrt()
                }
                Kind::Rollers { length } | Kind::Cones { length, .. } => {
                    552.0 * UNEVEN * (1.0 - g).powf(29.0 / 27.0) / (1.0 + g).powf(0.25)
                        * own.powf(2.0 / 9.0)
                        * d.powf(29.0 / 27.0)
                        * length.powf(7.0 / 9.0)
                        / count.powf(0.25)
                }
            }
        })
    }

    /// The even radial force it carries for a million turns, N: the dynamic
    /// load rating by the theory. Makers publish values of their own.
    pub fn dynamic(&self) -> f64 {
        // The mean force of a ball, as the race that turns and the one that
        // stands feel it, under half the ring.
        let (means, today) = match self.kind {
            Kind::Balls { .. } => ([0.407, 0.389], BALLS_TODAY),
            Kind::Rollers { .. } | Kind::Cones { .. } => ([0.377, 0.363], ROLLERS_TODAY),
        };
        let races = self.races();
        let whole = self.count as f64 * self.angle().cos();
        let of = |i: usize| means[i] * races[i] * whole;
        today * together([of(0), of(1)], self.law().power * self.law().scatter)
    }

    /// The pressure from which a race keeps lasting dents, MPa.
    pub fn dent(&self) -> f64 {
        match self.kind {
            Kind::Balls { .. } => DENT_OF_BALL,
            Kind::Rollers { .. } | Kind::Cones { .. } => DENT_OF_ROLLER,
        }
    }

    /// The radial force at rest that leaves the first lasting dent, N: the
    /// most loaded ball carries five times the mean.
    pub fn at_rest(&self) -> f64 {
        let inner = self.contacts()[0].force_of(self.dent());
        self.count as f64 * self.angle().cos() * inner / 5.0
    }

    /// The force below which a clean and well oiled race never tires, N: its
    /// pressure is 1500 MPa. For balls the part is (4200 / 1500)³; for rollers
    /// (4000 / 1500)² would give 7.1, and 8.2 is to be checked.
    fn endless(&self) -> f64 {
        let (part, power) = match self.kind {
            Kind::Balls { .. } => (22.0, 0.5),
            Kind::Rollers { .. } | Kind::Cones { .. } => (8.2, 0.3),
        };
        let large = (100.0 / self.circle).min(1.0).powf(power);
        self.at_rest() / part * large
    }

    /// The basic life under the forces of `state`. `rating`: the dynamic load
    /// rating its maker gives, else that of the theory.
    pub fn life(&self, state: &State, rating: Option<f64>) -> Result<Life, BearingError> {
        let law = self.law();
        let own = self.dynamic();
        let rating = rating.unwrap_or(own);
        positive(rating, "the dynamic load rating")?;
        let better = rating / own * today(self.kind);
        let races = self.races().map(|r| r * better);
        // The inner race turns under the load; a place of the outer one always
        // feels the same ball force, the largest most.
        let powers = [law.power, law.power * law.scatter];
        let felt = |i: usize| {
            let sum: f64 = (state.elements.iter())
                .map(|e| e.tiring[i].powf(powers[i]))
                .sum();
            (sum / state.elements.len() as f64).powf(1.0 / powers[i])
        };
        check(felt(1) > 0.0, "the load: nothing presses on the balls")?;
        let lives = [0, 1].map(|i| (races[i] / felt(i)).powf(law.power));
        let turns = lives
            .map(|l| l.powf(-law.scatter))
            .iter()
            .sum::<f64>()
            .powf(-1.0 / law.scatter);
        Ok(Life {
            turns,
            hours: hours(turns, state.speed),
            equivalent: rating / turns.powf(1.0 / law.usual),
        })
    }

    /// The life with its oil of `viscosity` mm²/s, `clean` between 0 (heavily
    /// soiled) and 1, reached by the part `wanted` of the bearings.
    pub fn modified(
        &self,
        life: &Life,
        state: &State,
        viscosity: f64,
        clean: f64,
        wanted: f64,
    ) -> Result<Modified, BearingError> {
        positive(viscosity, "the viscosity of the oil")?;
        check((0.0..=1.0).contains(&clean), "how clean the oil is")?;
        check((0.9..=0.99).contains(&wanted), "the reliability")?;
        let film = viscosity / enough(per_minute(state.speed), self.circle);
        let spared = clean * self.endless() / life.equivalent;
        let factor = for_oil(self.kind, film, spared);
        let turns = for_reliability(wanted) * factor * life.turns;
        Ok(Modified {
            film,
            factor,
            turns,
            hours: hours(turns, state.speed),
        })
    }

    /// Turns per minute times the middle diameter, mm/min: how fast it is for
    /// its size.
    pub fn speed_value(&self, speed: f64) -> f64 {
        per_minute(speed) * self.circle
    }
}

fn today(kind: Kind) -> f64 {
    match kind {
        Kind::Balls { .. } => BALLS_TODAY,
        Kind::Rollers { .. } | Kind::Cones { .. } => ROLLERS_TODAY,
    }
}

/// What two races carry together when each may fail.
fn together(both: [f64; 2], power: f64) -> f64 {
    both.iter()
        .map(|c| c.powf(-power))
        .sum::<f64>()
        .powf(-1.0 / power)
}

fn hours(turns: f64, speed: f64) -> Option<f64> {
    (speed > 0.0).then(|| turns * 1e6 / (60.0 * per_minute(speed)))
}

/// The viscosity that keeps the races apart, mm²/s, at `speed` 1/min.
fn enough(speed: f64, circle: f64) -> f64 {
    let slow = 45_000.0 * speed.max(1.0).powf(-0.83);
    let fast = 4500.0 / speed.max(1.0).sqrt();
    let of_speed = if speed < 1000.0 { slow } else { fast };
    of_speed / circle.sqrt()
}

/// The limits between which the factor for oil and dirt is known.
const FILMS: [f64; 2] = [0.1, 4.0];
const LARGEST: f64 = 50.0;

/// The factor for oil and dirt of ISO 281. Balls: compared with the equations
/// 2.24 to 2.26 of the IBC catalogue TI-I-4044. Rollers: to be checked.
///
/// `film` is the viscosity over that which is
/// enough, `spared` the endless load times the cleanness over the load.
fn for_oil(kind: Kind, film: f64, spared: f64) -> f64 {
    let film = film.clamp(FILMS[0], FILMS[1]);
    let range = usize::from(film >= 0.4) + usize::from(film >= 1.0);
    let fall = [0.054381, 0.19087, 0.071739][range];
    let (whole, part, bend, load, power) = match kind {
        Kind::Balls { .. } => (2.5671, [2.2649, 1.9987, 1.9987], 0.83, 1.0 / 3.0, 9.3),
        Kind::Rollers { .. } | Kind::Cones { .. } => {
            (1.5859, [1.3993, 1.2348, 1.2348], 1.0, 0.4, 9.185)
        }
    };
    let oil = (whole - part[range] / film.powf(fall)).max(0.0).powf(bend);
    let left = 1.0 - oil * spared.powf(load);
    if left <= 0.0 {
        return LARGEST;
    }
    (0.1 * left.powf(-power)).min(LARGEST)
}

#[cfg(test)]
#[path = "life_tests.rs"]
mod tests;
