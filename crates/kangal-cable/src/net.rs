// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs between nodes and the wires that go through them. Nodes are numbers.

/// A run and its length along the middle line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub ends: [usize; 2],
    pub length: f64,
    /// Groups of wires that must not go this way.
    pub not: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wire {
    pub ends: [usize; 2],
    pub diameter: f64,
    pub group: String,
}

/// The way of a wire.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// The runs, one after the other.
    pub runs: Vec<usize>,
    pub length: f64,
}

impl Way {
    /// The length to cut: with `more` at each end, up to the next `step`.
    pub fn to_cut(&self, more: f64, step: f64) -> f64 {
        let whole = self.length + 2.0 * more;
        if step > 0.0 {
            // What is a step but for rounding is that step.
            (whole / step - 1e-9).ceil() * step
        } else {
            whole
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub nodes: usize,
    pub runs: Vec<Run>,
}

impl Net {
    /// The shortest way of `wire`; `None`: there is none.
    pub fn way(&self, wire: &Wire) -> Option<Way> {
        let [from, to] = wire.ends;
        let mut best = vec![f64::INFINITY; self.nodes];
        let mut came: Vec<Option<(usize, usize)>> = vec![None; self.nodes];
        let mut done = vec![false; self.nodes];
        *best.get_mut(from)? = 0.0;
        loop {
            let open = (0..self.nodes).filter(|n| !done[*n] && best[*n].is_finite());
            let here = open.min_by(|a, b| best[*a].total_cmp(&best[*b]))?;
            if here == to {
                break;
            }
            done[here] = true;
            for (r, run) in self.runs.iter().enumerate() {
                let [a, b] = run.ends;
                let there = match here {
                    _ if a == here => b,
                    _ if b == here => a,
                    _ => continue,
                };
                let shut = !wire.group.is_empty() && run.not.contains(&wire.group);
                let length = best[here] + run.length;
                if !shut && length < best[there] {
                    best[there] = length;
                    came[there] = Some((r, here));
                }
            }
        }
        let mut runs = Vec::new();
        let mut at = to;
        while let Some((run, before)) = came[at].filter(|_| at != from) {
            runs.push(run);
            at = before;
        }
        runs.reverse();
        Some(Way {
            runs,
            length: best[to],
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::of_wires;

    /// A 0, B 1, C 2, D 3 at the ends; x 4, y 5 between.
    pub fn tree() -> Net {
        let run = |a, b, length| Run {
            ends: [a, b],
            length,
            not: Vec::new(),
        };
        Net {
            nodes: 6,
            runs: vec![
                run(0, 4, 300.0),
                run(4, 1, 120.0),
                run(4, 5, 200.0),
                run(5, 2, 150.0),
                run(5, 3, 80.0),
            ],
        }
    }

    fn wire(a: usize, b: usize, diameter: f64) -> Wire {
        Wire {
            ends: [a, b],
            diameter,
            group: String::new(),
        }
    }

    #[test]
    fn ways_lengths_and_thicknesses_by_hand() {
        let net = tree();
        let wires = [
            wire(0, 1, 1.0),
            wire(0, 2, 1.0),
            wire(0, 3, 2.0),
            wire(1, 3, 1.5),
        ];
        let ways: Vec<Way> = wires.iter().map(|w| net.way(w).unwrap()).collect();
        let lengths: Vec<f64> = ways.iter().map(|w| w.to_cut(30.0, 1.0)).collect();
        assert_eq!(lengths, [480.0, 710.0, 640.0, 460.0]);
        assert_eq!(ways[3].runs, [1, 2, 4]);
        let thick = |r: usize| {
            let inside = wires.iter().zip(&ways).filter(|(_, w)| w.runs.contains(&r));
            of_wires(&inside.map(|(w, _)| w.diameter).collect::<Vec<_>>(), 1.25)
        };
        for (r, wanted) in [(0, 3.0619), (1, 2.5), (2, 3.5), (4, 3.5)] {
            assert!((thick(r) - wanted).abs() < 1e-4, "run {r}");
        }
    }

    #[test]
    fn a_group_keeps_out_of_a_run_and_a_missing_way_is_none() {
        let mut net = tree();
        net.runs[2].not.push("power".into());
        let mut w = wire(0, 3, 1.0);
        assert!(net.way(&w).is_some());
        w.group = "power".into();
        assert_eq!(net.way(&w), None);
        net.runs.push(Run {
            ends: [0, 3],
            length: 900.0,
            not: Vec::new(),
        });
        assert_eq!(net.way(&w).unwrap().runs, [5]);
    }

    #[test]
    fn lengths_go_up_to_the_next_step() {
        let way = Way {
            runs: Vec::new(),
            length: 101.0,
        };
        assert_eq!(way.to_cut(0.0, 5.0), 105.0);
        assert_eq!(way.to_cut(2.0, 5.0), 105.0);
        assert_eq!(way.to_cut(0.0, 0.0), 101.0);
    }
}
