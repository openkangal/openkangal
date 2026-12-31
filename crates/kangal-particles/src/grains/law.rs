// SPDX-License-Identifier: AGPL-3.0-or-later
//! How two round bodies push each other where they touch.
//!
//! * Square to the contact: H. Hertz (1882) with a damper that gives the
//!   wanted bounce at any speed: Y. Tsuji, T. Tanaka, T. Ishida, Powder
//!   Technology 71 (1992); its closed form: E. Antypov, J. A. Elliott, EPL 94
//!   (2011).
//! * Along it: a spring after R. D. Mindlin (1949) that gives way at the
//!   friction of Coulomb; it is let off as the bodies part, so that no work
//!   comes from nowhere: C. Thornton, S. J. Cummins, P. W. Cleary, Powder
//!   Technology 233 (2013).
//! * Rolling: a spring against turning that gives way: J. Ai et al., Powder
//!   Technology 206 (2011), model C.
//! * Sticking: a pull of the same size as long as they touch: B. V. Derjaguin,
//!   V. M. Muller, Y. P. Toporov, J. Colloid Interface Sci. 53 (1975), right
//!   for small, hard, dry grains.

use super::soft::Soft;
use crate::error::ParticleError;
use glam::DVec3;
use std::f64::consts::PI;

/// A material.
#[derive(Clone, Debug, PartialEq)]
pub struct Stuff {
    pub name: String,
    /// Pa. A smaller one than the true one allows longer steps and hardly
    /// changes how grains flow while they overlap by less than about 1 %.
    pub young: f64,
    pub poisson: f64,
    /// kg/m³; of a wall it is of no matter.
    pub density: f64,
}

/// What happens between two materials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rub {
    /// How fast two bodies part, as a part of how fast they met: above 0, up
    /// to 1.
    pub bounce: f64,
    pub friction: f64,
    /// Moment against rolling by the push and the radius.
    pub rolling: f64,
    /// Work to part a square metre, J/m².
    pub sticky: f64,
    /// They are large and soft: sticking presses them flat, and they hold on
    /// until they are pulled apart (`soft.rs`), instead of a constant pull.
    pub soft: bool,
}

/// Two materials that meet.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Law {
    /// Pa: 1/E = (1 - ν₁²)/E₁ + (1 - ν₂²)/E₂.
    young: f64,
    /// Pa: 1/G = 2(2 - ν₁)(1 + ν₁)/E₁ + the same of the other.
    shear: f64,
    damping: f64,
    rub: Rub,
}

impl Law {
    pub fn new(a: &Stuff, b: &Stuff, rub: Rub) -> Law {
        let soft = |s: &Stuff| (1.0 - s.poisson * s.poisson) / s.young;
        let slack = |s: &Stuff| 2.0 * (2.0 - s.poisson) * (1.0 + s.poisson) / s.young;
        let log = rub.bounce.ln();
        Law {
            young: 1.0 / (soft(a) + soft(b)),
            shear: 1.0 / (slack(a) + slack(b)),
            damping: -log / log.hypot(PI),
            rub,
        }
    }
}

/// Two bodies that touch, seen by the first of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Meeting {
    /// 1/r = 1/r₁ + 1/r₂, m; likewise the mass, kg.
    pub radius: f64,
    pub mass: f64,
    /// How far they overlap, m.
    pub depth: f64,
    /// From the other one to this one.
    pub normal: DVec3,
    /// How this one moves as seen from the other where they touch, m/s.
    pub speed: DVec3,
    /// Likewise how it turns, rad/s.
    pub turning: DVec3,
}

/// What a contact remembers from step to step; all 0 when it is new.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Memory {
    /// The pull of the spring along the contact, N, and how stiff it was, N/m.
    pull: DVec3,
    stiff: f64,
    /// The moment of the spring against rolling, N·m.
    twist: DVec3,
    /// The radius of the contact, m, of soft grains that stick.
    half: f64,
    pub touching: bool,
    /// What the springs hold in store, J.
    held: f64,
    /// Of this blow: how fast they met at most, m/s, and what was lost square
    /// to the contact and along it, J.
    pub fast: f64,
    pub lost: [f64; 2],
    /// It ended in this step: `fast` and `lost` are those of all of it.
    pub ended: bool,
    /// m³ in the bridge, and of one that broke in this step.
    pub water: f64,
    pub spilt: f64,
}

impl Memory {
    /// Nothing to remember, nothing to tell.
    pub fn is_idle(&self) -> bool {
        !self.touching && !self.ended && self.water == 0.0 && self.spilt == 0.0
    }

    /// How wide the contact is at this overlap, m.
    pub fn half(&self, radius: f64, depth: f64) -> f64 {
        match self.half > 0.0 {
            true => self.half,
            false => (radius * depth.max(0.0)).sqrt(),
        }
    }

    /// What was told in the last step is over.
    pub fn go_on(&mut self) {
        self.spilt = 0.0;
        if self.ended {
            (self.ended, self.fast, self.lost) = (false, 0.0, [0.0; 2]);
        }
    }

    /// A step of a blow: how fast they part, m/s, what is lost square to the
    /// contact and along it and what is held now, J.
    pub fn add(&mut self, away: f64, square: f64, along: f64, held: f64) {
        self.touching = true;
        self.held = held;
        self.fast = self.fast.max(-away);
        self.lost[0] += square;
        self.lost[1] += along;
    }

    /// They let go of each other. What was still in store is lost, J.
    pub fn part(&mut self) -> f64 {
        let held = self.held;
        self.lost[0] += held;
        *self = Memory {
            ended: true,
            fast: self.fast,
            lost: self.lost,
            water: self.water,
            ..Memory::default()
        };
        held
    }
}

/// What this one gets; the other one gets the opposite.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Push {
    pub force: DVec3,
    /// Against rolling: beside the moment the force has about its middle.
    pub moment: DVec3,
    /// How hard the bodies press on each other, N, without the pull of the
    /// sticking.
    pub press: f64,
    /// How fast they rub along, m/s; 0 while friction holds them.
    pub rubs: f64,
    /// The radius of the contact, m.
    pub half: f64,
    /// J lost in this step: square to the contact, along it and by rolling.
    pub lost: [f64; 3],
    /// J the springs hold now.
    pub held: f64,
}

/// What a spring that gives way does in a step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Along {
    /// N, or N·m.
    pub pull: DVec3,
    /// What of the spring was let off because they part.
    kept: f64,
    pub rubs: f64,
    /// J.
    pub lost: f64,
    pub held: f64,
}

/// 2 √(5/6): makes the damper as strong as the bounce asks for.
const TSUJI: f64 = 1.825_741_858_350_553_8;
/// The part of critical damping against rolling to and fro.
const CALM: f64 = 0.3;

/// `v` without what it has along `n`.
fn across(v: DVec3, n: DVec3) -> DVec3 {
    v - n * v.dot(n)
}

/// `v`, no longer than `most`.
fn limited(v: DVec3, most: f64) -> DVec3 {
    let long = v.length();
    if long > most {
        v * (most / long)
    } else {
        v
    }
}

impl Law {
    /// What the contact does in a step of `dt`; `None` when they do not touch.
    pub fn push(&self, m: &Meeting, memory: &mut Memory, dt: f64) -> Option<Push> {
        let sticks = 2.0 * PI * m.radius * self.rub.sticky;
        let soft = self.soft(m.radius);
        // How wide the contact is, how hard the springs press, what they hold
        // in store and what is held together besides.
        let (half, spring, mut stored, sticks, more) = match soft {
            Some(s) => {
                if !memory.touching && m.depth <= 0.0 {
                    return None;
                }
                let a = s.contact(m.depth, memory.half)?;
                if !memory.touching {
                    // They snap together: that is lost at once.
                    let at = s.contact(0.0, 0.0).unwrap_or(a);
                    memory.held = s.stored(at);
                    memory.lost[0] -= memory.held;
                }
                memory.half = a;
                (a, s.force(a), s.stored(a), 0.0, 2.0 * s.most())
            }
            None => {
                if m.depth <= 0.0 {
                    return None;
                }
                let half = (m.radius * m.depth).sqrt();
                let press = 2.0 / 3.0 * (2.0 * self.young * half) * m.depth;
                let stored = 0.4 * press * m.depth - sticks * m.depth;
                (half, press, stored, sticks, 0.0)
            }
        };
        let stiff = 2.0 * self.young * half;
        let away = m.speed.dot(m.normal);
        let damper = TSUJI * self.damping * (stiff * m.mass).sqrt();
        // It may pull a little at the end: only so is the bounce as asked for.
        let press = spring - damper * away;
        let hold = (press + more).max(0.0);
        let square = damper * away * away * dt;
        let along = self.along(m, half, hold, memory, dt);
        let turned = self.rolls(m, stiff, hold, along.kept, memory, dt);
        stored += along.held + turned.held;
        let snapped = if memory.touching { 0.0 } else { memory.lost[0] };
        memory.add(away, square, along.lost + turned.lost, stored);
        Some(Push {
            force: m.normal * (press - sticks) + along.pull,
            moment: turned.pull,
            press: hold,
            rubs: along.rubs,
            half,
            lost: [square + snapped, along.lost, turned.lost],
            held: stored,
        })
    }

    /// The law of soft grains that stick, for those that are.
    fn soft(&self, radius: f64) -> Option<Soft> {
        let own = self.rub.soft && self.rub.sticky > 0.0;
        own.then(|| Soft::new(radius, self.young, self.rub.sticky))
    }

    /// So far apart two bodies may still hold each other, m.
    pub fn reach(&self, radius: f64) -> f64 {
        self.soft(radius).map_or(0.0, |s| s.reach())
    }

    /// How much stiffer against sliding than against pressing.
    pub fn slant(&self) -> f64 {
        4.0 * self.shear / self.young
    }

    pub fn young(&self) -> f64 {
        self.young
    }

    pub fn damping(&self) -> f64 {
        self.damping
    }

    /// The friction of a contact of radius `half` that is held by `hold`.
    fn along(&self, m: &Meeting, half: f64, hold: f64, memory: &mut Memory, dt: f64) -> Along {
        self.held_along(m, 8.0 * self.shear * half, hold, memory, dt)
    }

    /// The same with a spring of this stiffness, N/m.
    pub fn held_along(
        &self,
        m: &Meeting,
        stiff_along: f64,
        hold: f64,
        memory: &mut Memory,
        dt: f64,
    ) -> Along {
        let away = m.speed.dot(m.normal);
        // Along the contact, which has turned since the last step.
        let along = m.speed - m.normal * away;
        let kept = match memory.stiff > stiff_along {
            true => stiff_along / memory.stiff,
            false => 1.0,
        };
        let energy = |pull: DVec3, stiff: f64| match stiff > 0.0 {
            true => 0.5 * pull.length_squared() / stiff,
            false => 0.0,
        };
        let had = energy(memory.pull, memory.stiff);
        let before = memory.pull.length();
        let turned = across(memory.pull, m.normal).normalize_or_zero() * before * kept;
        let most = self.rub.friction * hold;
        let spring = turned - along * stiff_along * dt;
        let damper = TSUJI * self.damping * (stiff_along * m.mass).sqrt();
        let whole = spring - along * damper;
        let slips = whole.length() > most;
        let pull = limited(whole, most);
        memory.pull = limited(spring, most);
        memory.stiff = stiff_along;
        let held = energy(memory.pull, memory.stiff);
        Along {
            pull,
            kept,
            rubs: if slips { along.length() } else { 0.0 },
            lost: had - held - pull.dot(along) * dt,
            held,
        }
    }

    /// The moment against rolling, not against turning about the normal.
    fn rolls(
        &self,
        m: &Meeting,
        stiff: f64,
        hold: f64,
        kept: f64,
        memory: &mut Memory,
        dt: f64,
    ) -> Along {
        let size = self.rub.rolling * m.radius;
        if size <= 0.0 {
            return Along::default();
        }
        let stiff = 2.25 * stiff * size * size;
        let rolling = across(m.turning, m.normal);
        // The stiffness of the last step is not kept: near enough for a sum.
        let had = 0.5 * memory.twist.length_squared() / stiff;
        let spring = across(memory.twist, m.normal) * kept - rolling * stiff * dt;
        let inertia = 1.4 * m.mass * m.radius * m.radius;
        let damper = 2.0 * CALM * (inertia * stiff).sqrt();
        memory.twist = limited(spring, size * hold);
        let pull = limited(memory.twist - rolling * damper, size * hold);
        let held = 0.5 * memory.twist.length_squared() / stiff;
        Along {
            pull,
            lost: had - held - pull.dot(rolling) * dt,
            held,
            ..Along::default()
        }
    }

    /// How long two bodies that meet with `speed` touch, s (Hertz).
    pub fn lasts(&self, radius: f64, mass: f64, speed: f64) -> f64 {
        2.87 * (mass * mass / (radius * self.young * self.young * speed)).powf(0.2)
    }
}

impl Stuff {
    /// How long a wave along the surface needs over a grain of `radius`, s
    /// (Rayleigh, in the approximation of Y. Li et al., 2005).
    pub(crate) fn crossing(&self, radius: f64) -> f64 {
        let shear = self.young / (2.0 * (1.0 + self.poisson));
        PI * radius * (self.density / shear).sqrt() / (0.1631 * self.poisson + 0.8766)
    }

    pub(crate) fn check(&self) -> Result<(), ParticleError> {
        let good = self.young.is_finite()
            && self.young > 0.0
            && (0.0..0.5).contains(&self.poisson)
            && self.density.is_finite()
            && self.density > 0.0;
        match good {
            true => Ok(()),
            false => ParticleError::input(format!("{}: its values cannot be used", self.name)),
        }
    }
}

impl Rub {
    pub(crate) fn check(&self) -> Result<(), ParticleError> {
        let sizes = [self.friction, self.rolling, self.sticky];
        if !sizes.iter().all(|v| v.is_finite() && *v >= 0.0) {
            return ParticleError::input("friction, rolling and sticking are 0 or more");
        }
        if !(self.bounce > 0.0 && self.bounce <= 1.0) {
            return ParticleError::input("the bounce is above 0 and up to 1");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stuff() -> Stuff {
        Stuff {
            name: "glass".into(),
            young: 1e8,
            poisson: 0.25,
            density: 2500.0,
        }
    }

    fn law(rub: Rub) -> Law {
        Law::new(&stuff(), &stuff(), rub)
    }

    const PLAIN: Rub = Rub {
        bounce: 1.0,
        friction: 0.0,
        rolling: 0.0,
        sticky: 0.0,
        soft: false,
    };

    /// Follows one blow along the normal: the speed after it, the greatest
    /// depth and how long it lasted.
    fn blow(law: &Law, radius: f64, mass: f64, speed: f64) -> (f64, f64, f64) {
        let dt = law.lasts(radius, mass, speed) / 20_000.0;
        let (mut depth, mut v, mut deepest, mut time) = (0.0, speed, 0.0f64, 0.0);
        let mut memory = Memory::default();
        loop {
            depth += v * dt;
            time += dt;
            if depth <= 0.0 {
                return (-v, deepest, time);
            }
            deepest = deepest.max(depth);
            let meeting = Meeting {
                radius,
                mass,
                depth,
                normal: DVec3::Z,
                speed: DVec3::Z * -v,
                turning: DVec3::ZERO,
            };
            v -= law.push(&meeting, &mut memory, dt).unwrap().force.z / mass * dt;
        }
    }

    #[test]
    fn a_blow_goes_as_hertz_says_and_bounces_as_asked() {
        let (radius, mass, speed) = (2e-3, 1e-4, 0.7);
        let hard = law(PLAIN);
        let (after, deepest, time) = blow(&hard, radius, mass, speed);
        assert!((after / speed - 1.0).abs() < 1e-3);
        let stiff = 4.0 / 3.0 * hard.young * radius.sqrt();
        let most = (1.25 * mass * speed * speed / stiff).powf(0.4);
        assert!((deepest / most - 1.0).abs() < 1e-3);
        assert!((time / hard.lasts(radius, mass, speed) - 1.0).abs() < 3e-3);
        for bounce in [0.9, 0.5, 0.2] {
            for speed in [0.05, 3.0] {
                let soft = law(Rub { bounce, ..PLAIN });
                let (after, ..) = blow(&soft, radius, mass, speed);
                assert!((after / speed - bounce).abs() < 5e-3, "{after} of {speed}");
            }
        }
    }

    /// What a blow loses is what the bounce says, and soft grains that stick
    /// hold on after they stopped pressing.
    #[test]
    fn a_blow_loses_what_it_does_not_give_back() {
        let (radius, mass, speed) = (0.5e-3, 1e-5, 0.3);
        for soft in [false, true] {
            let law = law(Rub {
                bounce: if soft { 0.9 } else { 0.5 },
                sticky: if soft { 0.1 } else { 0.0 },
                soft,
                ..PLAIN
            });
            let dt = law.lasts(radius, mass, speed) / 50_000.0;
            let (mut depth, mut v, mut memory) = (0.0, speed, Memory::default());
            let mut furthest = 0.0f64;
            loop {
                depth += 0.5 * v * dt;
                let meeting = Meeting {
                    radius,
                    mass,
                    depth,
                    normal: DVec3::Z,
                    speed: DVec3::Z * -v,
                    turning: DVec3::ZERO,
                };
                let Some(push) = law.push(&meeting, &mut memory, dt) else {
                    memory.part();
                    break;
                };
                v -= push.force.z / mass * dt;
                depth += 0.5 * v * dt;
                furthest = furthest.max(-depth);
            }
            let gone = 0.5 * mass * (speed * speed - v * v);
            assert!(memory.ended && memory.fast >= 0.99 * speed);
            assert!(
                (memory.lost[0] / gone - 1.0).abs() < 5e-3,
                "{soft}: {gone:e}"
            );
            let far = if soft { 0.5 * law.reach(radius) } else { 1e-7 };
            assert_eq!(furthest > far, soft);
        }
    }

    #[test]
    fn friction_holds_up_to_its_limit_and_then_slips() {
        let law = law(Rub {
            friction: 0.4,
            bounce: 0.5,
            ..PLAIN
        });
        let mut memory = Memory::default();
        let mut meeting = Meeting {
            radius: 1e-3,
            mass: 1e-5,
            depth: 1e-6,
            normal: DVec3::Z,
            speed: DVec3::X * 1e-4,
            turning: DVec3::ZERO,
        };
        let first = law.push(&meeting, &mut memory, 1e-6).unwrap();
        assert_eq!(first.rubs, 0.0);
        assert!(first.force.x < 0.0, "it is held back");
        meeting.speed = DVec3::X * 0.5;
        let mut last = first;
        for _ in 0..1000 {
            last = law.push(&meeting, &mut memory, 1e-6).unwrap();
        }
        assert!((last.force.x / last.press + 0.4).abs() < 1e-12);
        assert_eq!(last.rubs, 0.5);
        // The spring is let off as the bodies part, and turns with them.
        let held = memory.pull.length();
        meeting.speed = DVec3::ZERO;
        meeting.depth *= 0.25;
        meeting.normal = DVec3::new(1.0, 0.0, 1.0).normalize();
        law.push(&meeting, &mut memory, 1e-6).unwrap();
        assert!(memory.pull.length() <= 0.5 * held * (1.0 + 1e-12));
        assert!(memory.pull.dot(meeting.normal).abs() < 1e-12 * held);
    }

    #[test]
    fn sticking_takes_the_force_that_was_told() {
        let law = law(Rub {
            sticky: 0.05,
            ..PLAIN
        });
        let meeting = Meeting {
            radius: 1e-3,
            mass: 1e-5,
            depth: 1e-15,
            normal: DVec3::Z,
            speed: DVec3::ZERO,
            turning: DVec3::ZERO,
        };
        let push = law.push(&meeting, &mut Memory::default(), 1e-6);
        let pull = push.unwrap().force.z;
        assert!((pull / (-2.0 * PI * 1e-3 * 0.05) - 1.0).abs() < 1e-3);
    }
}
