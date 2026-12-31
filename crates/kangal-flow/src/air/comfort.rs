// SPDX-License-Identifier: AGPL-3.0-or-later
//! How warm a person feels in a room, by the balance of the heat of the body: the mean vote
//! and the part of dissatisfied people after Fanger (ISO 7730), and how many a draught
//! troubles.

use super::humid::saturated;

/// W/m² of skin of a person who sits still.
const REST: f64 = 58.15;
/// m² K/W of one clo.
const CLO: f64 = 0.155;
/// Rounds for the temperature of the clothes, and how sure it has to be, in 100 K.
const ROUNDS: usize = 150;
const SURE: f64 = 1.5e-4;

/// A person and the air around.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comfort {
    /// Of the air and of what is around, mean of the walls, °C.
    pub air: f64,
    pub walls: f64,
    /// Of the air past the body, m/s.
    pub speed: f64,
    /// Pressure of the vapour, Pa.
    pub vapour: f64,
    /// How hard the person works, met, and how much of it goes outward as work, met.
    pub met: f64,
    pub work: f64,
    /// Of the clothes, clo.
    pub clo: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felt {
    /// Mean vote: -3 cold, 0 neither, 3 hot.
    pub vote: f64,
    /// Of a hundred people so many are not content.
    pub dissatisfied: f64,
    /// Of the outside of the clothes, °C.
    pub clothes: f64,
    /// All is within the range the formula was made for.
    pub within: bool,
}

impl Comfort {
    /// `vapour` from the relative humidity, 0 to 1.
    pub fn with_humidity(self, relative: f64) -> Comfort {
        Comfort {
            vapour: relative * saturated(self.air),
            ..self
        }
    }

    /// `None`: no such person or room, or no balance.
    pub fn felt(&self) -> Option<Felt> {
        let c = self;
        let given = [c.air, c.walls, c.speed, c.vapour, c.met, c.work, c.clo];
        let can_be = given.iter().all(|v| v.is_finite())
            && c.met > 0.0
            && c.clo >= 0.0
            && c.speed >= 0.0
            && c.vapour >= 0.0;
        if !can_be {
            return None;
        }
        let made = REST * c.met;
        let stays = made - REST * c.work;
        let holds = CLO * c.clo;
        let larger = match holds <= 0.078 {
            true => 1.0 + 1.29 * holds,
            false => 1.05 + 0.645 * holds,
        };
        let fourth = |t: f64| ((t + 273.0) / 100.0).powi(4);
        // 3.96e-8 with the temperatures in 100 K.
        let shines = |clothes: f64| 3.96 * larger * (fourth(clothes) - fourth(c.walls));
        let film = |clothes: f64| {
            let blown = 12.1 * c.speed.sqrt();
            blown.max(2.38 * (clothes - c.air).abs().powf(0.25))
        };
        let lost = |clothes: f64| shines(clothes) + larger * film(clothes) * (clothes - c.air);
        let skin = 35.7 - 0.028 * stays;
        // What the clothes let through less what they give off falls all the way.
        let over = |t: f64| skin - holds * lost(t) - t;
        let (mut low, mut high) = (
            skin.min(c.air).min(c.walls) - 1.0,
            skin.max(c.air).max(c.walls) + 1.0,
        );
        if !(over(low) > 0.0 && over(high) < 0.0) {
            return None;
        }
        let mut clothes = 0.5 * (low + high);
        for _ in 0..ROUNDS {
            clothes = 0.5 * (low + high);
            if over(clothes) > 0.0 {
                low = clothes;
            } else {
                high = clothes;
            }
            // Far below what is asked for: it costs a few rounds more.
            if high - low < 1e-4 * 100.0 * SURE {
                break;
            }
        }
        let sweat = 0.42 * (stays - REST).max(0.0);
        let load = stays
            - 3.05e-3 * (5733.0 - 6.99 * stays - c.vapour)
            - sweat
            - 1.7e-5 * made * (5867.0 - c.vapour)
            - 0.0014 * made * (34.0 - c.air)
            - lost(clothes);
        let vote = (0.303 * (-0.036 * made).exp() + 0.028) * load;
        let dissatisfied = 100.0 - 95.0 * (-0.03353 * vote.powi(4) - 0.2179 * vote * vote).exp();
        let within = (10.0..=30.0).contains(&c.air)
            && (10.0..=40.0).contains(&c.walls)
            && c.speed <= 1.0
            && (0.8..=4.0).contains(&c.met)
            && c.clo <= 2.0
            && c.vapour <= 2700.0
            && vote.abs() <= 2.0;
        Some(Felt {
            vote,
            dissatisfied,
            clothes,
            within,
        })
    }
}

/// What a person feels who moves by the work itself: m/s.
pub fn speed_felt(speed: f64, met: f64) -> f64 {
    speed + 0.3 * (met - 1.0).max(0.0)
}

/// Two sets of numbers for the draught are in print; the second is that of older editions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Draught {
    #[default]
    Usual,
    Older,
}

/// Of a hundred people so many are troubled by a draught: air of `t` °C at `speed` m/s that
/// goes up and down by `swings` percent. `None` outside 20 to 26 °C, 0.5 m/s and 10 to 60 %,
/// where the people were asked.
pub fn draught(t: f64, speed: f64, swings: f64, by: Draught) -> Option<f64> {
    let asked = (20.0..=26.0).contains(&t) && speed < 0.5 && (10.0..=60.0).contains(&swings);
    if !(asked && speed >= 0.0) {
        return None;
    }
    let [base, turbulent, power] = match by {
        Draught::Usual => [3.413, 0.369, 0.622],
        Draught::Older => [3.14, 0.37, 0.62],
    };
    let over = (speed - 0.05).max(0.0).powf(power);
    Some(((34.0 - t) * over * (base + turbulent * speed * swings)).min(100.0))
}
