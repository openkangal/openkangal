// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a reader must know of computed ice, in words.

use super::shot::Shot;
use super::{IceFound, Icing};
use crate::flow::PER_MM;
use glam::DVec3;

/// Larger drops splash, micrometres.
const SPLASH: f64 = 50.0;
/// The ice of a shot is thin against the wall under it: a part of its radius, and mm.
const OF_RADIUS: f64 = 0.05;
const THICK: f64 = 2.0;
/// Of a flow that tells the exchange of heat at a blunt nose itself.
const FINE: f64 = 5.0;
/// What flies straight brings a wall square to it a share of 1, and any other wall less. The flow
/// bends the ways of the drops and can crowd them beside a body, but not by half as much again on
/// a place as wide as a cell; a formula or the cells are wrong there.
const CROWDED: f64 = 1.5;
/// Parts of the water that are worth a word.
const SOME: f64 = 0.01;

/// Of all shots.
pub(super) struct Told {
    /// How often too thick the ice of a shot is, at most.
    over: f64,
    /// The largest share of any place, and where, m.
    crowded: (f64, DVec3),
    missing: bool,
    wet: bool,
    white: bool,
    /// Ice beside heated faces, by what runs there.
    behind: bool,
    hottest: f64,
}

fn say_crowded((share, at): (f64, DVec3), say: &mut dyn FnMut(String)) {
    if share <= CROWDED {
        return;
    }
    let at = at / PER_MM;
    say(format!(
        "Warning: at ({:.1}, {:.1}, {:.1}) mm {share:.1} times as much water strikes as flies \
         there, more than a stream can bring: do not trust the ice there. Smaller cells on that \
         face may mend it; please report it with the file",
        at.x, at.y, at.z
    ));
}

impl Told {
    pub fn of(shot: &Shot) -> Told {
        let mut out = Told {
            over: 0.0,
            crowded: (0.0, DVec3::ZERO),
            missing: false,
            wet: false,
            white: false,
            behind: false,
            hottest: f64::MIN,
        };
        out.also(shot);
        out
    }

    pub fn also(&mut self, shot: &Shot) {
        self.missing |= shot.missing;
        for (share, at) in shot.shares.iter().zip(&shot.centres) {
            if *share > self.crowded.0 {
                self.crowded = (*share, *at);
            }
        }
        let warms = shot.heated.contains(&true);
        for (k, f) in shot.ran.found.iter().enumerate() {
            let radius = 1.0 / shot.bends[k].max(f64::MIN_POSITIVE);
            let may = (OF_RADIUS * radius).min(THICK * PER_MM);
            self.over = kangal_field::larger(self.over, shot.thick[k] / may);
            if f.ice > 0.0 {
                self.white |= f.at < 0.0;
                self.wet |= f.at == 0.0;
                self.behind |= warms && !shot.heated[k] && shot.ran.comes[k] > 0.0;
            }
            self.hottest = self.hottest.max(f.at);
        }
    }

    pub fn notes(
        &self,
        own: &Icing,
        out: &IceFound,
        rough: bool,
        y_plus: Option<f64>,
    ) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        let mut say = |s: String| all.push(s);
        say_crowded(self.crowded, &mut say);
        if self.white {
            say(
                "White ice, where all water freezes at once: its thickness comes from what \
                 strikes there, the surest part of this computation"
                    .into(),
            );
        }
        if self.wet {
            let from = match own.nose {
                Some(d) => format!("the formula for the front line of a round nose of {d} mm"),
                None => "the flow".into(),
            };
            say(format!(
                "Clear ice, where water stays on it: its thickness comes from the exchange of \
                 heat, here by {from}, and is as doubtful as that"
            ));
            if !rough {
                say(
                    "Ice is rough and then passes more heat, but the walls are computed smooth: \
                     give them a height of grains with Moving Wall, often some 0.5 mm, and see \
                     what it changes. No law for it is confirmed"
                        .into(),
                );
            }
            if own.nose.is_none() && y_plus.is_some_and(|y| y > FINE) {
                say(format!(
                    "The first cells are up to {:.0} wall units thick: at a blunt nose the \
                     exchange of heat is then rough. Let layers of flat cells stand on the walls, \
                     or type the diameter of the nose",
                    y_plus.unwrap_or(0.0)
                ));
            }
        }
        if own.diameter > SPLASH {
            say(format!(
                "Drops above {SPLASH} µm splash, which is not computed: what strikes is an upper \
                 bound"
            ));
        }
        if self.over > 1.0 {
            let shots = (self.over * own.shots as f64).ceil();
            say(format!(
                "The ice of one shot is thicker than 2 mm or a twentieth of the radius under it: \
                 it changes the flow and what strikes. About {shots:.0} shots follow that"
            ));
        }
        if own.shots > 1 {
            say(
                "Each shot computes the flow around the ice of those before. The pictures of the \
                 flow, of what strikes and of the water are those of the clean bodies"
                    .into(),
            );
        }
        if self.missing {
            say(
                "Some drops strike beside the net they set out from or where the body has no \
                 cells: a little water is missing. Take smaller cells, or a room that reaches \
                 farther before the bodies"
                    .into(),
            );
        }
        let part = |v: f64| if out.lands > 0.0 { v / out.lands } else { 0.0 };
        if part(out.gathers) > SOME {
            say(format!(
                "{:.0} % of the water comes to edges and places where the air drives it no \
                 farther. There it stays liquid; whether it is blown off, drips or freezes there \
                 is not computed",
                100.0 * part(out.gathers)
            ));
        }
        if part(out.circles.abs()) > SOME {
            say(format!(
                "{:.0} % of the water goes round in circles behind an edge and is not told as ice",
                100.0 * part(out.circles.abs())
            ));
        }
        if self.behind {
            say(
                "Water runs off the heated faces and freezes behind them: heat them farther back, \
                 or so much that all of it dries"
                    .into(),
            );
        }
        if self.hottest > kangal_ice::WARMEST {
            say(format!(
                "Heated faces come to {:.0} °C: above 50 °C the law of the vapour is not \
                 confirmed",
                self.hottest
            ));
        }
        if own.body_at.is_some() {
            say("The bodies stay as cold as typed: the first ice freezes whole and thicker than on \
                 a body that takes no heat"
                .into());
        }
        say(
            "Not computed: horns of clear ice in depth, ice crystals, drops that splash, ice that \
             comes off, ice on rows that turn and blocked screens. This is a result for the design \
             desk and shows no aircraft or machine fit for ice"
                .into(),
        );
        all
    }
}
