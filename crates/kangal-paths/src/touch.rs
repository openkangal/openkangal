// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words that let the machine find a hole, an edge or a corner with a
//! switching ball in the spindle, and set the zero by it (docs/design/
//! touch-program.md). They are for one kind of control: one that reads RS274
//! with G38.2, numbered parameters and G10 L20.

use std::fmt::Write as _;

/// What is touched. The ball stands near it, lower than the top of the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing {
    /// Four touches from inside. Where its middle is in the program.
    Hole { middle: [f64; 2] },
    /// Along X (0) or Y (1), forth or back; where the edge is in the program.
    Edge {
        axis: usize,
        forth: bool,
        place: f64,
    },
    /// Outside of it, `beside` from both edges. `forth`: the ways along X and Y
    /// into the part. It is touched `inside` along each edge.
    Corner {
        forth: [bool; 2],
        place: [f64; 2],
        beside: f64,
        inside: f64,
    },
}

/// mm, mm/min.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub thing: Thing,
    /// Diameter of the ball.
    pub ball: f64,
    /// So far it looks for the metal before it gives up.
    pub reach: f64,
    /// Back between the quick touch and the slow one.
    pub back: f64,
    pub quick: f64,
    pub slow: f64,
    /// 1 to 6 for G54 to G59; `None`: only measured.
    pub zero: Option<u32>,
}

const AXES: [char; 2] = ['X', 'Y'];

/// The words of one program; a parameter for each touch.
struct Words<'a> {
    text: String,
    by: &'a Touch,
}

fn sign(forth: bool) -> f64 {
    if forth {
        1.0
    } else {
        -1.0
    }
}

impl Words<'_> {
    fn line(&mut self, words: &str) {
        let _ = writeln!(self.text, "{words}");
    }

    /// The place of the ball's middle at the touch goes to parameter `to`; then
    /// the ball stands `back` before it. It looks for the metal over `reach`.
    fn touch(&mut self, axis: usize, forth: bool, to: u32, reach: f64) {
        let (a, s, t) = (AXES[axis], sign(forth), *self.by);
        // G38.2 stops the program when it meets nothing.
        self.line(&format!("G91 G38.2 {a}{:.4} F{:.1}", s * reach, t.quick));
        self.line(&format!("G1 {a}{:.4} F{:.1}", -s * t.back, t.quick));
        self.line(&format!("G38.2 {a}{:.4} F{:.1}", 2.0 * s * t.back, t.slow));
        self.line(&format!("#{to}=#{}", 5061 + axis));
        self.line(&format!(
            "G90 G1 {a}[#{to}{:+.4}] F{:.1}",
            -s * t.back,
            t.quick
        ));
    }

    /// By `by` from where it stands, in the free.
    fn go(&mut self, axis: usize, by: f64) {
        let feed = self.by.quick;
        self.line(&format!("G91 G1 {}{by:.4} F{feed:.1}", AXES[axis]));
    }

    /// Here the program is at `place`.
    fn set(&mut self, axis: usize, place: f64) {
        if let Some(zero) = self.by.zero {
            self.line(&format!("G10 L20 P{zero} {}{place:.4}", AXES[axis]));
        }
    }

    /// Where the ball's middle is after a touch, told from an edge at `place`.
    fn before(&self, place: f64, forth: bool) -> f64 {
        place - sign(forth) * (0.5 * self.by.ball + self.by.back)
    }
}

impl Touch {
    /// Are all sizes there and possible?
    pub fn is_whole(&self) -> bool {
        let sizes = [self.ball, self.reach, self.back, self.quick, self.slow];
        let more = match self.thing {
            Thing::Corner { beside, inside, .. } => {
                // Beside the edge the ball must be free of it.
                beside > 0.5 * self.ball + self.back && inside > 0.5 * self.ball
            }
            _ => true,
        };
        let zero = self.zero.is_none_or(|z| (1..=6).contains(&z));
        more && zero && sizes.iter().all(|v| v.is_finite() && *v > 0.0) && self.reach > self.back
    }

    /// The program; `None` when [`Touch::is_whole`] says no. `name` stands at
    /// its head.
    pub fn write(&self, name: &str) -> Option<String> {
        if !self.is_whole() {
            return None;
        }
        let mut w = Words {
            text: String::new(),
            by: self,
        };
        let plain = |c: char| c.is_ascii_alphanumeric() || " .-_".contains(c);
        let name: String = name.chars().filter(|c| plain(*c)).collect();
        w.line(&format!("({name})"));
        w.line("(FOR A CONTROL THAT READS RS274 WITH G38.2, #1 TO #5063 AND G10 L20)");
        w.line("(NOT PROVED: TRY IT WITH A HAND ON THE STOP)");
        w.line("M5");
        w.line(&format!(
            "G17 G21 G40 G90 G94 G{}",
            53 + self.zero.unwrap_or(1)
        ));
        match self.thing {
            Thing::Hole { middle } => {
                for axis in [0, 1] {
                    let to = 101 + 2 * axis as u32;
                    w.touch(axis, true, to, self.reach);
                    // Twice as far: the ball stands at one wall by now, and
                    // each was in reach of where it began.
                    w.touch(axis, false, to + 1, 2.0 * self.reach);
                    let own = format!("[[#{to}+#{}]/2]", to + 1);
                    w.line(&format!("G90 G1 {}{own} F{:.1}", AXES[axis], self.quick));
                }
                // The second pair goes through the middle, so it is as far
                // apart as the hole is wide, less the ball.
                w.line(&format!("#105=[#103-#104+{:.4}]", self.ball));
                w.line("(DEBUG, DIAMETER #105)");
                w.set(0, middle[0]);
                w.set(1, middle[1]);
            }
            Thing::Edge { axis, forth, place } => {
                let axis = axis.min(1);
                w.touch(axis, forth, 101, self.reach);
                w.line(&format!("#105=[#101{:+.4}]", 0.5 * sign(forth) * self.ball));
                w.line("(DEBUG, EDGE AT #105)");
                let here = w.before(place, forth);
                w.set(axis, here);
            }
            Thing::Corner {
                forth,
                place,
                beside,
                inside,
            } => {
                for axis in [0, 1] {
                    let other = 1 - axis;
                    let along = sign(forth[other]) * (beside + inside);
                    let to = 101 + axis as u32;
                    w.go(other, along);
                    w.touch(axis, forth[axis], to, self.reach);
                    let half = 0.5 * sign(forth[axis]) * self.ball;
                    w.line(&format!("#{}=[#{to}{half:+.4}]", to + 4));
                    // As far from this edge as it was told, then back.
                    let away = beside - 0.5 * self.ball - self.back;
                    w.go(axis, -sign(forth[axis]) * away);
                    w.go(other, -along);
                }
                w.line("(DEBUG, CORNER AT #105 #106)");
                for axis in [0, 1] {
                    let here = place[axis] - sign(forth[axis]) * beside;
                    w.set(axis, here);
                }
            }
        }
        w.line("G90");
        w.line("M2");
        Some(w.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A control that knows the words above, and a ball in a world of its own.
    struct Machine<'a> {
        at: [f64; 2],
        /// From the machine to the zero in force.
        zero: [f64; 2],
        known: HashMap<u32, f64>,
        /// Does the ball meet metal with its middle there?
        meets: &'a dyn Fn([f64; 2]) -> bool,
        there: bool,
    }

    impl Machine<'_> {
        /// Sums, halves and parameters, in brackets or not.
        fn value(&self, text: &str) -> f64 {
            let text = text.trim();
            if let Some(half) = text.strip_suffix("/2]") {
                return self.value(&half[1..]) / 2.0;
            }
            let own = text.trim_start_matches('[').trim_end_matches(']');
            let mut sum = 0.0;
            let mut from = 0;
            let ends = own.char_indices().skip(1).filter(|c| "+-".contains(c.1));
            let ends: Vec<usize> = ends.map(|c| c.0).chain([own.len()]).collect();
            for end in ends {
                let one = &own[from..end];
                let s = if one.starts_with('-') { -1.0 } else { 1.0 };
                let one = one.trim_start_matches(['+', '-']);
                sum += s * match one.strip_prefix('#') {
                    Some(n) => self.known[&n.parse::<u32>().unwrap()],
                    None => one.parse().unwrap(),
                };
                from = end;
            }
            sum
        }

        fn run(&mut self, program: &str) {
            for line in program.lines() {
                if line.starts_with('(') || line.starts_with('M') {
                    continue;
                }
                if let Some((to, what)) = line.strip_prefix('#').and_then(|l| l.split_once('=')) {
                    let v = self.value(what);
                    self.known.insert(to.parse().unwrap(), v);
                    continue;
                }
                let words: Vec<&str> = line.split(' ').collect();
                for w in &words {
                    match *w {
                        "G90" => self.there = true,
                        "G91" => self.there = false,
                        _ => {}
                    }
                }
                let goal = words.iter().find(|w| w.starts_with(['X', 'Y']));
                let Some(goal) = goal else { continue };
                let axis = usize::from(goal.starts_with('Y'));
                let v = self.value(&goal[1..]);
                if words.contains(&"L20") {
                    self.zero[axis] = self.at[axis] - v;
                    continue;
                }
                let to = match self.there {
                    true => v + self.zero[axis],
                    false => v + self.at[axis],
                };
                self.go(axis, to, words.contains(&"G38.2"));
            }
        }

        fn go(&mut self, axis: usize, to: f64, looks: bool) {
            let from = self.at;
            let at = |t: f64| {
                let mut p = from;
                p[axis] += (to - from[axis]) * t;
                p
            };
            let n = 4000;
            let first = (1..=n).find(|k| (self.meets)(at(f64::from(*k) / f64::from(n))));
            assert_eq!(first.is_some(), looks, "{from:?} to {to} along {axis}");
            let Some(k) = first else {
                self.at[axis] = to;
                return;
            };
            let (mut free, mut in_it) =
                (f64::from(k - 1) / f64::from(n), f64::from(k) / f64::from(n));
            for _ in 0..60 {
                let m = 0.5 * (free + in_it);
                match (self.meets)(at(m)) {
                    true => in_it = m,
                    false => free = m,
                }
            }
            self.at = at(free);
            self.known
                .insert(5061 + axis as u32, self.at[axis] - self.zero[axis]);
        }
    }

    fn touch(thing: Thing) -> Touch {
        Touch {
            thing,
            ball: 6.0,
            reach: 30.0,
            back: 1.0,
            quick: 100.0,
            slow: 20.0,
            zero: Some(1),
        }
    }

    fn done<'a>(t: &Touch, at: [f64; 2], meets: &'a dyn Fn([f64; 2]) -> bool) -> Machine<'a> {
        let mut m = Machine {
            at,
            zero: [3.0, -2.0],
            known: HashMap::new(),
            meets,
            there: true,
        };
        m.run(&t.write("test").unwrap());
        m
    }

    /// A hole of 40 about (107.3, 52.1) of the machine, the ball 4 and 7 beside
    /// its middle: found, with its size, though the first two touches are on a
    /// chord.
    #[test]
    fn four_touches_give_the_middle_and_the_size_of_a_hole() {
        let meets = |p: [f64; 2]| (p[0] - 107.3).hypot(p[1] - 52.1) > 17.0;
        let t = touch(Thing::Hole {
            middle: [25.0, -10.0],
        });
        let m = done(&t, [111.3, 45.1], &meets);
        assert!((m.known[&105] - 40.0).abs() < 1e-3, "{}", m.known[&105]);
        assert!((m.zero[0] - 82.3).abs() < 1e-3, "{:?}", m.zero);
        assert!((m.zero[1] - 62.1).abs() < 1e-3, "{:?}", m.zero);
        // Only measured: the zero stays.
        let still = Touch { zero: None, ..t };
        assert_eq!(done(&still, [111.3, 45.1], &meets).zero, [3.0, -2.0]);
    }

    /// The part begins at X 50 or ends there; the ball has a radius of 3.
    #[test]
    fn an_edge_is_where_the_ball_touches_and_its_radius() {
        for forth in [true, false] {
            let s = sign(forth);
            let meets = |p: [f64; 2]| s * (p[0] - 50.0) > -3.0;
            let edge = Thing::Edge {
                axis: 0,
                forth,
                place: 12.0,
            };
            let m = done(&touch(edge), [50.0 - s * 15.0, 0.0], &meets);
            assert!((m.zero[0] - 38.0).abs() < 1e-3, "{:?}", m.zero);
            assert_eq!(m.zero[1], -2.0);
            assert!((m.known[&105] - 47.0).abs() < 1e-3);
        }
    }

    /// All four corners of a block from (20, 30) to (120, 90).
    #[test]
    fn a_corner_is_found_from_every_side() {
        let (lo, hi) = ([20.0, 30.0], [120.0, 90.0]);
        let meets = |p: [f64; 2]| {
            let far = |k: usize| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0);
            far(0).hypot(far(1)) < 3.0
        };
        for forth in [[true, true], [false, true], [true, false], [false, false]] {
            let corner = [0, 1].map(|k| if forth[k] { lo[k] } else { hi[k] });
            // By hand it stands only about where it should.
            let at = [0, 1].map(|k| corner[k] - sign(forth[k]) * [11.0, 9.0][k]);
            let t = touch(Thing::Corner {
                forth,
                place: [0.0, 5.0],
                beside: 10.0,
                inside: 10.0,
            });
            let m = done(&t, at, &meets);
            assert!((m.zero[0] - corner[0]).abs() < 1e-3, "{:?}", m.zero);
            assert!((m.zero[1] - corner[1] + 5.0).abs() < 1e-3, "{:?}", m.zero);
        }
    }

    #[test]
    fn what_cannot_be_done_is_not_written() {
        let edge = touch(Thing::Edge {
            axis: 1,
            forth: true,
            place: 0.0,
        });
        assert!(edge.write("a(b)").unwrap().starts_with("(ab)\n"));
        assert!(Touch { ball: 0.0, ..edge }.write("").is_none());
        assert!(Touch {
            zero: Some(7),
            ..edge
        }
        .write("")
        .is_none());
        let near = Thing::Corner {
            forth: [true; 2],
            place: [0.0; 2],
            beside: 3.0,
            inside: 10.0,
        };
        assert!(touch(near).write("").is_none());
    }
}
