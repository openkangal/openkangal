// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the walls do to a grain, and which of its places on them are those of
//! the last step.

use super::super::flat::{self, Placed};
use super::super::law::{Meeting, Memory};
use super::super::state::{Body, Part};
use super::{Around, Felt, Kept, Rules, PLACES};
use crate::walls::{Hit, Touch, BALL};
use glam::DVec3;

/// Two contacts on one wall are the same one when their normals are at most
/// this far apart, as a cosine: a ball that rolls from triangle to triangle.
const SAME: f64 = 0.9;

/// Which of the places on walls of the last step is this one.
struct Known {
    before: [Option<Kept>; PLACES],
    used: [bool; PLACES],
}

impl Known {
    fn of(out: &mut Felt) -> Known {
        Known {
            before: std::mem::take(&mut out.kept),
            used: [false; PLACES],
        }
    }

    /// What it remembers; it is used up by that.
    fn memory(&mut self, wall: usize, normal: DVec3) -> Option<Memory> {
        let same = |k: &Kept| usize::from(k.wall) == wall && k.normal.dot(normal) > SAME;
        let found =
            (0..PLACES).find(|i| !self.used[*i] && self.before[*i].as_ref().is_some_and(same))?;
        self.used[found] = true;
        let mut own = self.before[found]?.memory;
        own.go_on();
        Some(own)
    }

    /// Those that were not found again are over.
    fn close(self, out: &mut Felt) {
        for (i, kept) in self.before.into_iter().enumerate() {
            let Some(mut k) = kept.filter(|_| !self.used[i]) else {
                continue;
            };
            k.memory.go_on();
            if k.memory.touching {
                out.lost[0] += k.memory.part();
                out.is_told = true;
                out.gone[i] = Some(k);
            }
        }
    }
}

/// Adds what the walls do to ball `own` of `body`.
pub(super) fn on_walls(
    own: &Part,
    body: &Body,
    around: &Around,
    rules: &Rules,
    dt: f64,
    out: &mut Felt,
) {
    let mut known = Known::of(out);
    let mut touches: Vec<Touch> = Vec::new();
    let mut count = 0;
    let reach = own.radius + rules.longest;
    'walls: for (w, wall) in around.walls.iter().enumerate() {
        if !wall.is_there(around.time) {
            continue;
        }
        let pose = &around.poses[w];
        around.grids[w].touches(pose.back(own.at), reach, BALL, &mut touches);
        for t in &touches {
            if count == PLACES {
                break 'walls;
            }
            let normal = pose.turn * t.normal;
            let place = pose.out(t.foot);
            let mut memory = known.memory(w, normal).unwrap_or_default();
            let depth = own.radius - t.distance;
            let [moves, turns] = around.goes(w, place);
            let meeting = Meeting {
                radius: own.radius,
                mass: body.mass,
                depth,
                normal,
                speed: body.velocity + body.spin.cross(place - body.at) - moves,
                turning: body.spin - turns,
            };
            let stuffs = [own.stuff as usize, wall.stuff];
            let law = rules.law(stuffs[0], stuffs[1]);
            let (push, lost) = rules.meet(law, &meeting, &mut memory, dt);
            out.lost[0] += lost;
            let mut leads = 0.0;
            if let Some(warm) = rules.warm {
                if let Some(end) = warm.walls[w] {
                    let half = push.as_ref().map_or(0.0, |p| p.half);
                    leads = warm.leads(stuffs, half, 2.0 * own.radius, -depth);
                    out.warms[0] += leads * (end - body.temperature);
                    out.warms[1] += leads;
                }
            }
            let Some(push) = push else {
                // Something may be left to tell.
                if !memory.is_idle() {
                    out.is_told = true;
                    out.kept[count] = Some(Kept {
                        wall: w as u16,
                        normal,
                        memory,
                        leads,
                    });
                    count += 1;
                }
                continue;
            };
            out.is_told |= memory.ended || memory.spilt > 0.0 || rules.asks(&memory);
            out.work += (push.force.dot(moves) + push.moment.dot(turns)) * dt;
            out.force += push.force;
            out.moment += (place - body.at).cross(push.force) + push.moment;
            out.press += push.press;
            out.deepest = out.deepest.max(depth / own.radius);
            out.count(&push, 1.0);
            if depth > 0.0 {
                if let Some(outlet) = wall.outlets.get(t.triangle as usize) {
                    out.outlet = out.outlet.max(*outlet);
                }
            }
            out.kept[count] = Some(Kept {
                wall: w as u16,
                normal,
                memory,
                leads,
            });
            out.hits[count] = Some(Hit {
                wall: w as u16,
                triangle: t.triangle,
                at: place,
                force: -push.force,
                press: push.press,
                rubs: push.rubs,
            });
            count += 1;
        }
    }
    known.close(out);
}

/// The same for a body with flat faces.
pub(super) fn flat_on_walls(
    placed: &Placed,
    own: &Part,
    body: &Body,
    around: &Around,
    rules: &Rules,
    dt: f64,
    out: &mut Felt,
) {
    let mut known = Known::of(out);
    let mut count = 0;
    'walls: for (w, wall) in around.walls.iter().enumerate() {
        if !wall.is_there(around.time) {
            continue;
        }
        let pose = &around.poses[w];
        let at = pose.back(own.at);
        let seen = placed.seen(|p| pose.back(p), pose.turn.inverse());
        let near = around.grids[w].around(at);
        for (mut patch, triangle) in flat::on_wall(&seen, near, own.radius, BALL) {
            if count == PLACES {
                break 'walls;
            }
            patch.normal = pose.turn * patch.normal;
            patch.place = pose.out(patch.place);
            let (normal, place) = (patch.normal, patch.place);
            let mut memory = known.memory(w, normal).unwrap_or_default();
            let [moves, turns] = around.goes(w, place);
            let meeting = Meeting {
                radius: own.radius,
                mass: body.mass,
                depth: patch.depth,
                normal,
                speed: body.velocity + body.spin.cross(place - body.at) - moves,
                turning: body.spin - turns,
            };
            let law = rules.law(own.stuff as usize, wall.stuff);
            let push = flat::push(law, &meeting, &patch, own.radius, &mut memory, dt);
            out.work += push.force.dot(moves) * dt;
            out.force += push.force;
            out.moment += (place - body.at).cross(push.force);
            out.press += push.press;
            out.deepest = out.deepest.max(patch.depth / own.radius);
            out.count(&push, 1.0);
            if let Some(outlet) = wall.outlets.get(triangle as usize) {
                out.outlet = out.outlet.max(*outlet);
            }
            out.kept[count] = Some(Kept {
                wall: w as u16,
                normal,
                memory,
                leads: 0.0,
            });
            out.hits[count] = Some(Hit {
                wall: w as u16,
                triangle,
                at: place,
                force: -push.force,
                press: push.press,
                rubs: push.rubs,
            });
            count += 1;
        }
    }
    known.close(out);
}
