// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Rolling Bearing study says about its bearing, in words, and how far
//! the method can be trusted there.

use super::rolling::Found;
use crate::analysis::{FormValues, Weight};
use crate::engines::rotor::per_minute;
use kangal_bearing::{Kind, Squeeze, State};

/// Above this share of the dynamic rating the theory of the life no longer
/// holds, and below the other one balls may slide instead of rolling.
const HEAVY: f64 = 0.5;
const LIGHT: f64 = 0.01;
/// Turns a minute times mm, above which stirred oil makes more heat than the
/// formulas say: 120 mm bearings flooded with oil made about 15 kW at 25 000
/// 1/min (NASA TN D-7870), several times as much.
const FAST: f64 = 1e6;
/// The film is thick enough above, and hardly there below this share of the
/// viscosity it takes.
const THIN: f64 = 0.4;

/// How many balls do not touch the inner race.
fn free(state: &State) -> usize {
    state.elements.iter().filter(|e| e.forces[0] <= 0.0).count()
}

/// Hours as one reads them.
fn hours(v: f64) -> String {
    match v {
        v if v >= 1e6 => "more than a million h".to_owned(),
        v if v >= 100.0 => format!("{v:.0} h"),
        v => format!("{v:.2} h"),
    }
}

impl Found {
    pub(super) fn say(&self, out: FormValues) -> FormValues {
        let out = self.say_load(out);
        let out = self.say_life(out);
        let out = self.say_speed(out);
        self.say_method(out)
    }

    fn say_load(&self, out: FormValues) -> FormValues {
        let (b, state) = (&self.asked.bearing, &self.now().state);
        let [inner, outer] = state.most_pressed();
        let mut out = out;
        if inner.max(outer) >= b.dent() {
            out = out.say(
                Weight::Critical,
                format!(
                    "The largest pressure, {:.0} MPa, leaves lasting dents in the races; they \
                     begin at {:.0} MPa.",
                    inner.max(outer),
                    b.dent()
                ),
            );
        }
        let (loose, all) = (free(state), state.elements.len());
        if loose == all {
            return out.say(
                Weight::Critical,
                "No ball or roller touches the inner race: without a load or a preload the \
                 shaft is not held.",
            );
        }
        if loose > 0 && free(&self.all[0].state) == 0 {
            out = out.say(
                Weight::Warning,
                format!(
                    "At the running speed {loose} of {all} leave the inner race, which all \
                     touch at rest: more preload keeps them on it."
                ),
            );
        }
        if self.asked.work.fixed {
            let own = self.asked.work.axial + self.asked.work.preload;
            out = out.say(
                Weight::Note,
                format!(
                    "Held by a nut, the axial force goes from {own:.0} N at rest to {:.0} N at \
                     the running speed.",
                    state.axial
                ),
            );
        }
        out
    }

    fn say_life(&self, mut out: FormValues) -> FormValues {
        let now = self.now();
        let Some(life) = now.life else {
            return out;
        };
        let share = life.equivalent / self.asked.rating.unwrap_or(self.asked.bearing.dynamic());
        if share > HEAVY {
            out = out.say(
                Weight::Warning,
                "The load is above half the dynamic load rating: the theory of the life does \
                 not hold there.",
            );
        } else if share < LIGHT {
            out = out.say(
                Weight::Warning,
                "The load is below a hundredth of the dynamic load rating: the balls or rollers \
                 may slide instead of rolling, which wears them out before they tire.",
            );
        }
        if let Some(h) = life.hours {
            out = out.say(
                Weight::Note,
                format!(
                    "Nine of ten such bearings reach {} at the running speed.",
                    hours(h)
                ),
            );
        }
        let Some(m) = &self.modified else {
            return out;
        };
        if m.film < THIN {
            out = out.say(
                Weight::Warning,
                format!(
                    "The oil is too thin for this speed and size: it has {:.0} % of the \
                     viscosity that keeps the races apart.",
                    100.0 * m.film
                ),
            );
        }
        if let Some(h) = m.hours {
            out = out.say(
                Weight::Note,
                format!(
                    "With the oil, its dirt and the reliability asked for: {}. The factor for \
                     oil and dirt is {:.2}.",
                    hours(h),
                    m.factor
                ),
            );
        }
        match self.asked.bearing.kind {
            Kind::Balls { .. } => out,
            Kind::Rollers { .. } | Kind::Cones { .. } => out.say(
                Weight::Warning,
                "To be checked: no open source was found to hold the constants of the factor \
                 for oil and dirt of roller bearings against. Do not rely on the modified life \
                 alone.",
            ),
        }
    }

    fn say_speed(&self, out: FormValues) -> FormValues {
        let speed = self.now().state.speed;
        let fast = self.asked.bearing.speed_value(speed);
        if fast <= FAST {
            return out;
        }
        out.say(
            Weight::Warning,
            format!(
                "At {:.0} 1/min it is fast for its size (speed times middle diameter {:.2} \
                 million): stirred oil makes several times the heat given here, and the inner \
                 ring grows and loosens on its shaft.",
                per_minute(speed),
                fast / 1e6
            ),
        )
    }

    fn say_method(&self, mut out: FormValues) -> FormValues {
        if self.asked.rating.is_none() {
            out = out.say(
                Weight::Note,
                "The load ratings are worked out from the balls or rollers; type the dynamic \
                 one of the maker when it is known.",
            );
        }
        if self
            .asked
            .support
            .is_some_and(|s| s.film.is_some_and(is_wide))
        {
            out = out.say(
                Weight::Warning,
                "The squeezed film goes out over more than 0.4 of its gap: it stiffens fast \
                 there and the shaft can jump from one swing to another.",
            );
        }
        let not_in = match self.asked.bearing.kind {
            Kind::Balls { .. } => "the turning moments of the balls",
            Kind::Rollers { .. } => {
                "that a roller leans a little more on one race than on the other"
            }
            Kind::Cones { .. } => {
                "what the ribs rub at the ends of the rollers, which makes most of the heat of a \
                 slow bearing"
            }
        };
        out.say(
            Weight::Note,
            format!(
                "An estimate by formulas, for stiff rings; not in it are {not_in}, the heat \
                 that loosens or tightens the bearing, and the bending of thin rings."
            ),
        )
    }
}

fn is_wide(film: Squeeze) -> bool {
    film.reach > 0.4
}
