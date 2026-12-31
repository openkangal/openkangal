// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints between walls, bars and solids
//! (docs/design/thin-part-case.md, "Walls, bars and solids in one study").
//!
//! The end of a wall or of a bar on a solid, and the end of a bar on the side
//! of a wall, move with the mean of what lies under their whole area: moments
//! arrive as pairs of forces, and nothing is stiffened. Everything else is
//! stiff over the way between both middles.

use super::ground::Ground;
use super::solids::triangles;
use super::SolidPart;
use crate::thin::bars::{pieces, BarShape};
use crate::thin::faces::{Faces, OnFace};
use crate::thin::several::Weld;
use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_shell::{Link, Model, Place};
use std::collections::{BTreeMap, BTreeSet};

/// A body as the joints see it.
pub(super) enum Body<'b> {
    Wall {
        faces: &'b Faces<'b>,
        /// The first of its points in the model.
        first: u32,
        /// Of the joint of its ends to a solid, mm; `None`: as thick as it is.
        width: Option<f64>,
    },
    Bar {
        shape: &'b BarShape,
        /// Its points in the model, from the first end to the second.
        line: Vec<u32>,
    },
    Solid {
        part: &'b SolidPart<'b>,
        /// Its number in the model.
        body: u32,
    },
}

/// The end of a wall or a bar: a point with the area it stands for.
struct End {
    point: u32,
    area: Vec<(DVec3, f64)>,
    /// How far the area may be from what it touches, mm.
    beyond: f64,
}

/// What of a body is in a joint.
#[derive(Default)]
struct Site<'b> {
    ends: Vec<End>,
    /// Of a solid, or the side of a wall.
    ground: Option<Ground>,
    /// The nodes of that solid.
    nodes: BTreeSet<Place>,
    /// The side of a bar.
    line: Option<(&'b BarShape, &'b [u32])>,
}

/// What is known of the places of the model.
#[derive(Default)]
struct Taken {
    /// Held, or moving with others: they cannot follow anything else.
    bound: BTreeSet<Place>,
    /// Others move with them.
    carries: BTreeSet<Place>,
}

impl Taken {
    fn of(model: &Model) -> Taken {
        let mut out = Taken::default();
        out.bound.extend(model.holds.iter().map(|h| h.place));
        out.bound.extend(model.rails.iter().map(|r| r.place));
        model.links.iter().for_each(|l| out.add(l));
        out
    }

    fn add(&mut self, link: &Link) {
        match link {
            Link::Follow { place, of } => {
                self.bound.insert(*place);
                self.carries.extend(of.iter().map(|o| Place::Point(o.0)));
            }
            Link::Mean { point, of } => {
                self.bound.insert(Place::Point(*point));
                self.carries.extend(of.iter().map(|o| o.0));
            }
        }
    }

    fn is_free(&self, place: Place) -> bool {
        !self.bound.contains(&place) && !self.carries.contains(&place)
    }
}

/// The ends of walls on a face, each point with its part of the area.
fn rims(faces: &Faces, first: u32, on: &[OnFace], width: Option<f64>) -> Vec<End> {
    /// Along a rim, and through the wall.
    const ALONG: usize = 4;
    const THROUGH: usize = 6;
    let mut out: BTreeMap<u32, End> = BTreeMap::new();
    let rims = on.iter().filter_map(|f| match f {
        OnFace::End(all) => Some(all),
        OnFace::Side(_) => None,
    });
    for rim in rims.flatten() {
        let [a, b] = rim.ends.map(|p| faces.middle.points[p as usize]);
        let up = faces.up(rim.shell);
        let wide = width.unwrap_or(rim.thickness);
        let area = a.distance(b) * wide / (ALONG * THROUGH) as f64;
        for i in 0..ALONG {
            let s = (i as f64 + 0.5) / ALONG as f64;
            for j in 0..THROUGH {
                let t = (j as f64 + 0.5) / THROUGH as f64 - 0.5;
                let x = a.lerp(b, s) + up * (rim.offset + t * wide);
                for (p, share) in rim.ends.into_iter().zip([1.0 - s, s]) {
                    let end = out.entry(p).or_insert(End {
                        point: p + first,
                        area: Vec::new(),
                        beyond: 0.25 * rim.thickness,
                    });
                    end.area.push((x, area * share));
                }
            }
        }
    }
    out.into_values().collect()
}

fn site<'b>(body: &'b Body<'b>, faces: &[FaceId]) -> Result<Site<'b>, AnalysisError> {
    let mut out = Site::default();
    match body {
        Body::Wall {
            faces: walls,
            first,
            width,
        } => {
            // A narrow face between walls carries nothing; the others do.
            let on: Vec<OnFace> = faces.iter().filter_map(|f| walls.on(*f).ok()).collect();
            out.ends = rims(walls, *first, &on, *width);
            out.ground = Some(Ground::of_walls(walls, *first, &on)).filter(|g| !g.is_empty());
        }
        Body::Bar { shape, line } => {
            for (end, own) in shape.end_faces.iter().enumerate() {
                let own: Vec<FaceId> = own.iter().copied().filter(|f| faces.contains(f)).collect();
                if own.is_empty() {
                    continue;
                }
                out.ends.push(End {
                    point: line[end * (line.len() - 1)],
                    area: pieces(shape, &own),
                    beyond: 0.1 * shape.width(),
                });
            }
            if out.ends.is_empty() {
                out.line = Some((shape, line));
            }
        }
        Body::Solid { part, body } => {
            let mesh = &part.mesh.mesh;
            let own = triangles(mesh, faces)?;
            let nodes = own.iter().flatten();
            out.nodes = nodes
                .map(|n| Place::Solid {
                    body: *body,
                    node: *n,
                })
                .collect();
            out.ground = Some(Ground::of_skin(mesh, *body, &own)).filter(|g| !g.is_empty());
        }
    }
    Ok(out)
}

/// Joins what the welds name; both sides of none are walls alone or bars alone.
pub(super) fn join(
    model: &mut Model,
    bodies: &[Body],
    welds: &[Weld],
) -> Result<(), AnalysisError> {
    let mut taken = Taken::of(model);
    for weld in welds {
        let [one, two] = weld.bodies;
        if one == two || one.max(two) >= bodies.len() {
            return Err(AnalysisError::BadInput("the bodies of a weld"));
        }
        let sites = [
            site(&bodies[one], &weld.faces[0])?,
            site(&bodies[two], &weld.faces[1])?,
        ];
        let mut own = Joining {
            model,
            taken: &mut taken,
            made: 0,
            busy: 0,
            gap: weld.gap,
        };
        own.pair(&sites)?;
        if own.made == 0 {
            let why = match own.busy {
                0 => "its faces do not lie on each other",
                _ => {
                    "what it joins is held, or joined to something else, already: hold only one of \
                     both bodies there"
                }
            };
            return Err(AnalysisError::Condition(format!("{}: {why}", weld.name)));
        }
    }
    Ok(())
}

struct Joining<'m> {
    model: &'m mut Model,
    taken: &'m mut Taken,
    made: usize,
    /// Places that touch but cannot follow.
    busy: usize,
    /// The way they may be apart, [`Weld::gap`].
    gap: f64,
}

impl Joining<'_> {
    fn tie(&mut self, place: Place, link: Link) {
        if !self.taken.is_free(place) {
            self.busy += 1;
            return;
        }
        self.taken.add(&link);
        self.model.links.push(link);
        self.made += 1;
    }

    fn follow(&mut self, place: Place, of: Vec<(u32, f64)>) {
        self.tie(place, Link::Follow { place, of });
    }

    fn pair(&mut self, sites: &[Site; 2]) -> Result<(), AnalysisError> {
        for k in [0, 1] {
            let (one, other) = (&sites[k], &sites[1 - k]);
            // An end that stands on something.
            if let Some(ground) = &other.ground {
                for end in &one.ends {
                    if let Some(of) = ground.below(&end.area, end.beyond + self.gap) {
                        let point = end.point;
                        self.tie(Place::Point(point), Link::Mean { point, of });
                    }
                }
            }
            if let Some((shape, line)) = other.line {
                let own = one.ends.iter().map(|e| Place::Point(e.point));
                self.on_line(own.chain(one.nodes.iter().copied()), shape, line)?;
            }
        }
        let [one, two] = sites;
        match (&one.ground, &two.ground) {
            (Some(a), Some(b)) => match (one.nodes.is_empty(), two.nodes.is_empty()) {
                (true, false) => self.on_wall(&two.nodes, a)?,
                (false, true) => self.on_wall(&one.nodes, b)?,
                // The finer side follows the coarser one.
                (false, false) if one.nodes.len() > two.nodes.len() => {
                    self.on_solid(&one.nodes, b)?;
                }
                (false, false) => self.on_solid(&two.nodes, a)?,
                (true, true) => {}
            },
            (Some(ground), None) => self.stiffener(two, ground)?,
            (None, Some(ground)) => self.stiffener(one, ground)?,
            (None, None) => self.end_to_end(sites)?,
        }
        Ok(())
    }

    fn at(&self, place: Place) -> Result<DVec3, AnalysisError> {
        self.model.at(place).map_err(crate::thin::in_words)
    }

    /// Nodes of a solid on the side of a wall.
    fn on_wall(&mut self, nodes: &BTreeSet<Place>, wall: &Ground) -> Result<(), AnalysisError> {
        for node in nodes {
            let foot = wall.under(self.at(*node)?, self.gap);
            if let Some(of) = foot.and_then(|f| f.points()) {
                self.follow(*node, of);
            }
        }
        Ok(())
    }

    /// Nodes of a solid on another one: each over a point that moves with the
    /// triangle under it.
    fn on_solid(&mut self, nodes: &BTreeSet<Place>, other: &Ground) -> Result<(), AnalysisError> {
        // Curved faces cut into triangles do not meet: a part of the way
        // between the nodes may lie between them.
        let places: Result<Vec<DVec3>, AnalysisError> = nodes.iter().map(|n| self.at(*n)).collect();
        let places = places?;
        let (low, high) =
            (places.iter()).fold((DVec3::MAX, DVec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
        let beyond = 0.1 * (high - low).length() / (nodes.len() as f64).sqrt() + self.gap;
        for (node, x) in nodes.iter().zip(places) {
            let Some(foot) = other.under(x, beyond) else {
                continue;
            };
            if !self.taken.is_free(*node) {
                self.busy += 1;
                continue;
            }
            let point = self.model.points.len() as u32;
            self.model.points.push(foot.at);
            let of = foot.spread();
            self.tie(Place::Point(point), Link::Mean { point, of });
            self.follow(*node, vec![(point, 1.0)]);
        }
        Ok(())
    }

    /// A bar that lies along a wall with its side.
    fn stiffener(&mut self, bar: &Site, wall: &Ground) -> Result<(), AnalysisError> {
        let Some((shape, line)) = bar.line else {
            return Ok(());
        };
        for p in line {
            let place = Place::Point(*p);
            let foot = wall.under(self.at(place)?, 0.5 * shape.width() + self.gap);
            if let Some(of) = foot.and_then(|f| f.points()) {
                self.follow(place, of);
            }
        }
        Ok(())
    }

    /// Places on the side of a bar move with the two points they lie between.
    fn on_line(
        &mut self,
        places: impl Iterator<Item = Place>,
        shape: &BarShape,
        line: &[u32],
    ) -> Result<(), AnalysisError> {
        let own: Result<Vec<f64>, AnalysisError> = (line.iter())
            .map(|p| Ok(shape.foot(self.at(Place::Point(*p))?).t))
            .collect();
        let own = own?;
        for place in places {
            let x = self.at(place)?;
            let foot = shape.foot(x);
            // Beyond an end, and beside the line.
            let over = (x - foot.at).dot(foot.along);
            let far = (x - foot.at - foot.along * over).length();
            let aside = 0.6 * shape.width() + self.gap;
            if far > aside || over.abs() > aside {
                continue;
            }
            let t = foot.t;
            let after = own.partition_point(|a| *a <= t).clamp(1, own.len() - 1);
            let share = ((t - own[after - 1]) / (own[after] - own[after - 1])).clamp(0.0, 1.0);
            let of = [(line[after - 1], 1.0 - share), (line[after], share)];
            self.follow(place, of.into_iter().filter(|o| o.1 > 0.0).collect());
        }
        Ok(())
    }

    /// The ends of walls that meet the end of a bar follow it.
    fn end_to_end(&mut self, sites: &[Site; 2]) -> Result<(), AnalysisError> {
        // That of a bar is a single one with the whole area.
        let [one, two] = sites;
        let (bar, wall) = match one.ends.len() <= two.ends.len() {
            true => (one, two),
            false => (two, one),
        };
        let Some(bar) = bar.ends.first() else {
            return Ok(());
        };
        let near = bar.area.iter().map(|a| a.0);
        let (low, high) = near.fold((DVec3::MAX, DVec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
        let more = DVec3::splat(bar.beyond + self.gap);
        for end in &wall.ends {
            let place = Place::Point(end.point);
            let x = self.at(place)?;
            if x.cmpge(low - more).all() && x.cmple(high + more).all() {
                self.follow(place, vec![(bar.point, 1.0)]);
            }
        }
        Ok(())
    }
}
