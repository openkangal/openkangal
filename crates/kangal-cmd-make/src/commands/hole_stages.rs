// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is made on a hole after it is drilled: its wider top and its thread,
//! each with a tool of its own (docs/design/tool-paths.md, "After the drill").

use super::clamped::Bore;
use kangal_paths::holes::tip;
use kangal_paths::moves::Cycle;

/// The wider part at the top of a hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Head {
    /// Flat down to `depth`.
    Bore { diameter: f64, depth: f64 },
    /// A cone of `angle` (radians) from the top.
    Sink { diameter: f64, angle: f64 },
    /// As wide down to `depth`, then the cone.
    Drill {
        diameter: f64,
        depth: f64,
        angle: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    pub diameter: f64,
    pub pitch: f64,
    /// From the top of the hole; `None`: all the way through.
    pub depth: Option<f64>,
    pub left: bool,
}

/// A tool that follows the drill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    /// A flat end, or a cone of the angle (radians) to its tip.
    Head {
        diameter: f64,
        angle: Option<f64>,
    },
    Tap {
        diameter: f64,
        pitch: f64,
    },
}

impl Tool {
    pub fn is(&self, other: &Tool) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        match (*self, *other) {
            (
                Tool::Head { diameter, angle },
                Tool::Head {
                    diameter: d,
                    angle: a,
                },
            ) => {
                near(diameter, d)
                    && match (angle, a) {
                        (Some(x), Some(y)) => near(x, y),
                        (x, y) => x.is_none() && y.is_none(),
                    }
            }
            (
                Tool::Tap { diameter, pitch },
                Tool::Tap {
                    diameter: d,
                    pitch: p,
                },
            ) => near(diameter, d) && near(pitch, p),
            _ => false,
        }
    }

    /// The height of its tip below its whole width.
    pub fn end(&self) -> f64 {
        match *self {
            Tool::Head {
                diameter,
                angle: Some(angle),
            } => tip(diameter, angle),
            _ => 0.0,
        }
    }
}

/// The tools the tops of `bores` need, one for each size.
pub fn heads(bores: &[&Bore]) -> Vec<Tool> {
    distinct(bores.iter().filter_map(|b| b.head.map(head_tool)))
}

/// The taps, for right-hand threads.
pub fn taps(bores: &[&Bore]) -> Vec<Tool> {
    distinct(bores.iter().filter_map(|b| tap_tool(b)))
}

fn distinct(all: impl Iterator<Item = Tool>) -> Vec<Tool> {
    let mut out: Vec<Tool> = Vec::new();
    for t in all {
        if !out.iter().any(|o| o.is(&t)) {
            out.push(t);
        }
    }
    out
}

pub fn head_tool(h: Head) -> Tool {
    let (diameter, angle) = match h {
        Head::Bore { diameter, .. } => (diameter, None),
        Head::Sink { diameter, angle }
        | Head::Drill {
            diameter, angle, ..
        } => (diameter, Some(angle)),
    };
    Tool::Head { diameter, angle }
}

pub fn tap_tool(b: &Bore) -> Option<Tool> {
    let t = b.thread.filter(|t| !t.left && t.pitch > 0.0)?;
    let (diameter, pitch) = (t.diameter, t.pitch);
    Some(Tool::Tap { diameter, pitch })
}

/// How far below the top of `bore` the end of `tool` goes; `None`: it is not for
/// this hole. `out`: how far a tap goes on below a hole that goes through.
pub fn depth(bore: &Bore, tool: &Tool, out: f64) -> Option<f64> {
    match tool {
        Tool::Head { .. } => {
            let head = bore.head.filter(|h| head_tool(*h).is(tool))?;
            Some(match head {
                Head::Bore { depth, .. } => depth,
                Head::Sink { .. } => tool.end(),
                Head::Drill { depth, .. } => depth + tool.end(),
            })
        }
        Tool::Tap { .. } => {
            tap_tool(bore).filter(|t| t.is(tool))?;
            let own = bore.thread.and_then(|t| t.depth);
            Some(own.unwrap_or(bore.depth + out))
        }
    }
}

/// The turns, feed (mm/min) and cycle of `tool`. A tap goes down by its pitch
/// with every turn, whatever feed was told.
pub fn cut(tool: &Tool, turns: f64, feed_a_turn: f64) -> (f64, Cycle) {
    match tool {
        // The floor and the cone are cut clean while it waits a little.
        Tool::Head { .. } => (turns * feed_a_turn, Cycle::Dwell(0.2)),
        Tool::Tap { pitch, .. } => (turns * pitch, Cycle::Tap),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn bore(head: Option<Head>, thread: Option<Thread>) -> Bore {
        Bore {
            top: DVec3::ZERO,
            diameter: 6.8,
            depth: 20.0,
            through: true,
            head,
            thread,
        }
    }

    #[test]
    fn a_top_and_a_thread_take_a_tool_each() {
        let right = 90f64.to_radians();
        let sink = bore(
            Some(Head::Sink {
                diameter: 16.0,
                angle: right,
            }),
            None,
        );
        let flat = bore(
            Some(Head::Bore {
                diameter: 15.0,
                depth: 8.6,
            }),
            None,
        );
        let thread = |left, depth| {
            let (diameter, pitch) = (8.0, 1.25);
            let t = Thread {
                diameter,
                pitch,
                depth,
                left,
            };
            bore(None, Some(t))
        };
        let all = [&sink, &flat, &sink];
        let tools = heads(&all);
        assert_eq!(tools.len(), 2);
        // A cone of 90 degrees is as deep as half as wide.
        assert!((depth(&sink, &tools[0], 1.0).unwrap() - 8.0).abs() < 1e-9);
        assert_eq!(depth(&flat, &tools[0], 1.0), None);
        assert_eq!(depth(&flat, &tools[1], 1.0), Some(8.6));
        let (blind, open, left) = (
            thread(false, Some(12.0)),
            thread(false, None),
            thread(true, None),
        );
        let taps = taps(&[&blind, &open, &left]);
        assert_eq!(taps.len(), 1, "no left-hand one");
        assert_eq!(depth(&blind, &taps[0], 1.0), Some(12.0));
        assert_eq!(depth(&open, &taps[0], 1.0), Some(21.0));
        assert_eq!(depth(&left, &taps[0], 1.0), None);
        let (feed, cycle) = cut(&taps[0], 320.0, 0.08);
        assert_eq!((feed, cycle), (400.0, Cycle::Tap));
    }
}
