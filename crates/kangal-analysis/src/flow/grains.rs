// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small grains or drops a flow carries: where they go, how many of them meet a wall, and
//! where that is asked for what they do on their way (`grains/acts.rs`).

mod acts;
mod pass;
mod starts;
mod turns;

pub(super) use acts::check;
pub use acts::{Acts, Drops, Jet};
pub use pass::{Done, Filmed, Worn};
pub(super) use turns::{felt, ready};

use super::case::{Does, FluidPlace};
use super::compute::FlowRoom;
use super::PER_MM;
use crate::structure::BodyFace;
use glam::DVec3;
use kangal_field::RoomLine;
use kangal_flow::spray::{Crowd, Way};
use kangal_flow::{Flow, Place, Sizes, Strike, Track, TrackEnd};
pub(super) use pass::on_skins;
use pass::{crowded, done, keeps, pass};

/// Points of a line that is kept, at most.
const POINTS: usize = 300;
/// Groups the grains are told in by their size, and how many each has at least.
const GROUPS: usize = 8;
const IN_GROUP: usize = 10;
/// Micrometres to metres.
const MICRO: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub struct Grains {
    /// Micrometres; of a spread the size 36.8 % of the mass is coarser than.
    pub diameter: f64,
    /// They differ in size.
    pub spread: Option<Spread>,
    /// kg/m³.
    pub density: f64,
    /// m/s².
    pub gravity: DVec3,
    /// How many are followed.
    pub count: usize,
    /// Eddies throw them about; no: they feel the mean flow alone.
    pub eddies: bool,
    /// What a wall does with them, and what these faces do instead.
    pub walls: Strike,
    pub at_faces: Vec<(Vec<BodyFace>, Strike)>,
    /// Another one gives another run of chance.
    pub seed: u64,
    /// What they do; `None`: they go along and no more.
    pub acts: Option<Acts>,
    /// They come out of these, not with the fluid.
    pub nozzles: Vec<Jet>,
    /// Of the gas around drops, Pa absolute.
    pub pressure: f64,
}

impl Default for Grains {
    /// Fine sand that stays where it hits.
    fn default() -> Grains {
        Grains {
            diameter: 50.0,
            spread: None,
            density: 2650.0,
            gravity: DVec3::ZERO,
            count: 200,
            eddies: false,
            walls: Strike::Sticks,
            at_faces: Vec::new(),
            seed: 0,
            acts: None,
            nozzles: Vec::new(),
            pressure: 101_325.0,
        }
    }
}

/// How the sizes differ, after Rosin and Rammler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// The larger, the more alike.
    pub evenness: f64,
    /// Micrometres.
    pub least: f64,
    pub most: f64,
}

/// Where the grains went, as parts of all that set out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swarm {
    pub lines: Vec<RoomLine>,
    /// They stay on a wall.
    pub caught: f64,
    /// They left with the fluid.
    pub left: f64,
    /// They dried away.
    pub dried: f64,
    /// They were still on their way when the counting ended.
    pub lingers: f64,
    /// Those that would fly straight against the bodies and do meet them, over all
    /// that would; `None` in a passage.
    pub hits: Option<f64>,
    /// Mean time from start to end of those that left, s.
    pub stay: Option<f64>,
    /// How often a grain came back from a wall, on the average; `None` where all stay.
    pub bounces: Option<f64>,
    /// By size, the smallest first, each group the same mass; empty for one size.
    pub by_size: Vec<SizeGroup>,
    /// Where it was asked for what they do.
    pub done: Option<Done>,
    /// What a reader must know of it.
    pub notes: Vec<String>,
}

/// Grains of nearly the same size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SizeGroup {
    /// The smallest and the largest, micrometres.
    pub sizes: [f64; 2],
    /// Parts of the group.
    pub caught: f64,
    pub left: f64,
}

impl Grains {
    /// The largest there is, micrometres.
    pub(super) fn largest(&self) -> f64 {
        self.spread.map_or(self.diameter, |s| s.most)
    }

    /// How much of its speed a grain keeps at a wall is nowhere confirmed for the pair at hand.
    fn bounce_unconfirmed(&self) -> Option<&'static str> {
        let all = || std::iter::once(&self.walls).chain(self.at_faces.iter().map(|f| &f.1));
        if all().any(|s| matches!(s, Strike::HardOnMetal)) {
            return Some(
                "The numbers for hard grains that bounce on metal are not confirmed by an open \
                 source: take what is caught as a trend, or type measured ones",
            );
        }
        all()
            .any(|s| matches!(s, Strike::Bounces { .. }))
            .then_some(
            "How much of its speed a grain keeps at a wall is a typed value, not confirmed: vary \
             it to see what it decides",
        )
    }

    /// What a reader of the numbers must know.
    pub(super) fn remarks(&self, of: &FlowRoom) -> Vec<String> {
        let mut out = Vec::new();
        if of.stirred {
            let said = match self.eddies {
                false => {
                    "Grains follow the mean flow: eddies would throw more of the small ones \
                     against the walls. Switch the eddies on in the study"
                }
                true => {
                    "The eddies that throw the grains about are taken as equally strong in all \
                     directions, also beside a wall, where in truth those square to it are \
                     weaker: of fine dust a little too much is caught"
                }
            };
            out.push(said.to_owned());
        }
        out.extend(self.bounce_unconfirmed().map(str::to_owned));
        out.extend(self.of_acts());
        if self.largest() * MICRO > 0.5 * of.fine.near {
            out.push(
                "The largest grains are not small beside the cells: they are followed as points \
                 that do not disturb the flow, which such grains do"
                    .to_owned(),
            );
        }
        out
    }

    /// Of each one followed, micrometres.
    fn sizes(&self, count: usize) -> Vec<f64> {
        let Some(s) = self.spread else {
            return vec![self.diameter; count];
        };
        let law = Sizes {
            middle: self.diameter,
            evenness: s.evenness,
            least: s.least,
            most: s.most,
        };
        law.of(count, self.seed)
    }
}

pub(super) fn swarm(of: &FlowRoom, flow: &Flow, grains: &Grains) -> Swarm {
    let (mut spray, mut each) = pass(of, flow, grains, &Crowd::default());
    if grains.does().drops.is_some_and(|d| d.joins.is_some()) {
        // Whom a drop meets is known only once all have flown.
        (spray, each) = pass(of, flow, grains, &spray.crowd);
    }
    let known = |w: &&Way| w.track.end != TrackEnd::Outside;
    let all: Vec<&Way> = spray.ways.iter().filter(known).collect();
    let first = || all.iter().filter(|w| !w.is_child);
    let whole: f64 = first().map(|w| w.began).sum();
    let part = |n: f64| if whole > 0.0 { n / whole } else { 0.0 };
    let ground = ground(of);
    let stays = |t: &Track| match t.end {
        TrackEnd::At(Place::Wall(_)) => true,
        TrackEnd::At(place) => Some(place) == ground,
        _ => false,
    };
    let leaves = |t: &Track| matches!(t.end, TrackEnd::At(_)) && !stays(t);
    let meets = |t: &Track| t.bounces > 0 || matches!(t.end, TrackEnd::At(Place::Wall(_)));
    let ended = |how: &dyn Fn(&Track) -> bool| -> f64 {
        let own = all.iter().filter(|w| how(&w.track));
        own.map(|w| w.left).sum()
    };
    let splashed: f64 = all.iter().map(|w| w.splashed).sum();
    let met = first().filter(|w| meets(&w.track)).count();
    let gone: Vec<&Track> = (all.iter().map(|w| &w.track))
        .filter(|t| leaves(t))
        .collect();
    let time: f64 = gone.iter().filter_map(|t| t.time.last()).sum();
    let seen = match of.case.place {
        FluidPlace::Around(s) if grains.nozzles.is_empty() => {
            Some(of.skins.seen_along(s.velocity, s.mirror).area)
        }
        _ => None,
    };
    let bouncy = !keeps(&grains.walls) || grains.at_faces.iter().any(|a| !keeps(&a.1));
    let back: usize = all.iter().map(|w| w.track.bounces).sum();
    // What sets out in pieces belongs to no size.
    let alike = !grains.does().drops.is_some_and(|d| d.breaks);
    let sized = || -> Vec<(f64, Track)> {
        let own = spray.ways.iter().filter(known);
        own.map(|w| (w.first / MICRO, w.track.clone())).collect()
    };
    let counted = grains.acts.is_some_and(|a| a.amount > 0.0) || !grains.nozzles.is_empty();
    Swarm {
        caught: part(ended(&stays) + splashed),
        left: part(ended(&leaves)),
        dried: part(all.iter().map(|w| w.dried).sum()),
        lingers: part(ended(&|t| !stays(t) && !leaves(t))),
        hits: seen
            .filter(|s| *s > 0.0)
            .map(|seen| met as f64 * each / seen),
        stay: (!gone.is_empty()).then(|| time / gone.len() as f64),
        bounces: bouncy.then(|| back as f64 / all.len().max(1) as f64),
        by_size: match grains.spread {
            Some(_) if alike => groups(&sized(), stays, leaves),
            _ => Vec::new(),
        },
        lines: all.iter().map(|w| line(&w.track)).collect(),
        done: counted.then(|| done(of, flow, grains, &spray)),
        notes: (counted.then(|| crowded(of, &spray)).flatten())
            .into_iter()
            .collect(),
    }
}

/// The side of the box a stream has as its ground.
fn ground(of: &FlowRoom) -> Option<Place> {
    match of.case.place {
        FluidPlace::Around(s) => s.ground.map(|g| Place::Side(g.side)),
        _ => None,
    }
}

/// What each wall does with a grain; the last one named holds. Where half of a flow is cut off
/// they come back as their mirror images come over.
fn by_wall(of: &FlowRoom, grains: &Grains) -> impl Fn(Place) -> Strike + Sync {
    let usual = grains.walls;
    let mut own: Vec<(u32, Strike)> = Vec::new();
    for (faces, strike) in &grains.at_faces {
        let walls = (faces.iter()).filter_map(|f| of.rows.wall(f.body, f.face));
        own.extend(walls.map(|w| (w, *strike)));
    }
    let mirror = Strike::Bounces {
        square: 1.0,
        along: 1.0,
    };
    for w in of.case.walls.iter().filter(|w| w.does == Does::Slips) {
        let walls = (w.faces.iter()).filter_map(|f| of.rows.wall(f.body, f.face));
        own.extend(walls.map(|w| (w, mirror)));
    }
    let (ground, cut) = match of.case.place {
        FluidPlace::Around(s) => (ground(of), s.mirror.map(Place::Side)),
        _ => (None, None),
    };
    move |place| match place {
        Place::Wall(w) => {
            let named = own.iter().rev().find(|o| o.0 == w);
            named.map_or(usual, |o| o.1)
        }
        side if Some(side) == cut => mirror,
        side if Some(side) == ground => usual,
        _ => Strike::Sticks,
    }
}

/// Each grain stands for the same mass, so groups of as many grains do too.
fn groups(
    all: &[(f64, Track)],
    stays: impl Fn(&Track) -> bool,
    leaves: impl Fn(&Track) -> bool,
) -> Vec<SizeGroup> {
    let mut order: Vec<&(f64, Track)> = all.iter().collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let count = (all.len() / IN_GROUP).clamp(1, GROUPS);
    let first = |g: usize| g * order.len() / count;
    (0..count)
        .map(|g| &order[first(g)..first(g + 1)])
        .filter(|own| !own.is_empty())
        .map(|own| {
            let part = |of: &dyn Fn(&Track) -> bool| {
                own.iter().filter(|a| of(&a.1)).count() as f64 / own.len() as f64
            };
            SizeGroup {
                sizes: [own[0].0, own[own.len() - 1].0],
                caught: part(&stays),
                left: part(&leaves),
            }
        })
        .collect()
}

/// A track in mm with no more points than a picture needs.
fn line(t: &Track) -> RoomLine {
    let each = t.points.len().div_ceil(POINTS).max(1);
    let last = t.points.len() - 1;
    let kept: Vec<usize> = (0..=last)
        .filter(|i| (last - i) % each == 0 || *i == 0)
        .collect();
    RoomLine {
        points: (kept.iter())
            .map(|i| (t.points[*i] / PER_MM).to_array())
            .collect(),
        speed: kept.iter().map(|i| t.speed[*i]).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(end: TrackEnd) -> Track {
        Track {
            points: vec![DVec3::ZERO],
            speed: vec![0.0],
            time: vec![0.0],
            bounces: 0,
            end,
        }
    }

    #[test]
    fn a_bounce_is_told_as_not_confirmed() {
        let mut g = Grains::default();
        assert_eq!(g.bounce_unconfirmed(), None);
        let bounces = Strike::Bounces {
            square: 0.5,
            along: 0.8,
        };
        g.at_faces = vec![(Vec::new(), bounces)];
        assert!(g.bounce_unconfirmed().unwrap().contains("typed value"));
        g.walls = Strike::HardOnMetal;
        assert!(g.bounce_unconfirmed().unwrap().contains("on metal"));
    }

    /// Of 100 grains of 1 to 100 µm those above 50 stay on the wall.
    #[test]
    fn groups_by_size_hold_the_same_mass() {
        let end = |d: usize| match d > 50 {
            true => TrackEnd::At(Place::Wall(0)),
            false => TrackEnd::At(Place::Opening(0)),
        };
        let all: Vec<_> = (1..=100).rev().map(|d| (d as f64, track(end(d)))).collect();
        let stays = |t: &Track| t.end == TrackEnd::At(Place::Wall(0));
        let leaves = |t: &Track| t.end == TrackEnd::At(Place::Opening(0));
        let g = groups(&all, stays, leaves);
        assert_eq!(g.len(), GROUPS);
        assert_eq!((g[0].sizes[0], g[7].sizes[1]), (1.0, 100.0));
        assert!(g[..4].iter().all(|g| g.left == 1.0 && g.caught == 0.0));
        assert!(g[4..].iter().all(|g| g.caught == 1.0));
        assert_eq!(groups(&all[..5], stays, leaves).len(), 1);
        assert!(groups(&[], stays, leaves).is_empty());
    }
}
