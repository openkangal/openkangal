// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaping a blade by hand (docs/design/bladed-wheel.md, "Shaping by
//! hand"): the lines of hub and casing, the blade angle along the hub, half
//! way and the tip, and the thickness at hub and tip, each moved by points.
//!
//! What is kept is the change against the sized shape, as a part of the
//! blade's length, an angle, or a part of the thickness: the ends stay with
//! the dimensions of the wheel, and a wheel sized again keeps its shaping.
//! [`WheelSpec::drawn`] and [`WheelSpec::put_point`] speak of the curves
//! themselves, in mm and radians.

pub mod change;

use crate::blade::Meridian;
use crate::spec::{Fibres, Path, WheelSpec};
use crate::wheel::WheelError;
use change::{Change, APART, MOST};
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// Points of a drawn curve, and where a shaped one is checked.
const DRAWN: usize = 48;
/// The steepest a blade angle may become, rad.
const STEEPEST: f64 = 1.48;
/// The least that is left of the sized thickness.
const THINNEST: f64 = 0.1;
/// The least room between hub and casing, as a part of the sized one.
const NARROWEST: f64 = 0.15;

/// Points `[way, change]` between the ends of a curve.
type Points = Vec<[f64; 2]>;

/// The changes of the curves; none: as sized.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shaping {
    /// Away from the axis (at a rim: to the front), parts of the length.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hub: Points,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub casing: Points,
    /// At the hub, half way and at the tip; rad, positive as at the back.
    #[serde(default, skip_serializing_if = "none")]
    pub angles: [Points; 3],
    /// At the hub and at the tip, parts of the sized thickness.
    #[serde(default, skip_serializing_if = "none")]
    pub thickness: [Points; 2],
}

fn none<const N: usize>(all: &[Points; N]) -> bool {
    all.iter().all(Vec::is_empty)
}

/// One of the curves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    Hub,
    Casing,
    Angle(usize),
    Thickness(usize),
}

impl Line {
    pub const ALL: [Line; 7] = [
        Line::Hub,
        Line::Casing,
        Line::Angle(0),
        Line::Angle(1),
        Line::Angle(2),
        Line::Thickness(0),
        Line::Thickness(1),
    ];
}

impl Shaping {
    pub fn is_none(&self) -> bool {
        *self == Shaping::default()
    }

    pub fn of(&self, line: Line) -> &Points {
        match line {
            Line::Hub => &self.hub,
            Line::Casing => &self.casing,
            Line::Angle(k) => &self.angles[k],
            Line::Thickness(k) => &self.thickness[k],
        }
    }

    pub fn of_mut(&mut self, line: Line) -> &mut Points {
        match line {
            Line::Hub => &mut self.hub,
            Line::Casing => &mut self.casing,
            Line::Angle(k) => &mut self.angles[k],
            Line::Thickness(k) => &mut self.thickness[k],
        }
    }
}

/// A curve as a designer sees it: `[z, r]` of a line of the flow path in mm,
/// else the way along the blade against the angle in rad or the thickness in
/// mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub sized: Vec<[f64; 2]>,
    pub now: Vec<[f64; 2]>,
    /// The points that move it.
    pub points: Vec<[f64; 2]>,
}

fn ways() -> impl Iterator<Item = f64> {
    (0..=DRAWN).map(|k| k as f64 / DRAWN as f64)
}

fn curve(points: &Points, flat: bool, name: &'static str) -> Result<Option<Change>, WheelError> {
    if points.is_empty() {
        return Ok(None);
    }
    let change = Change::through(points, flat).ok_or(WheelError::BadValue(name))?;
    Ok(Some(change))
}

/// The line moved by the points, and where the blades start and end on it.
fn moved(
    (line, ends): (Meridian, [f64; 2]),
    points: &Points,
) -> Result<(Meridian, [f64; 2]), WheelError> {
    let Some(change) = curve(points, true, "hand_line")? else {
        return Ok((line, ends));
    };
    let size = line.length(ends[0], ends[1]);
    let way = |t: f64| (t - ends[0]) / (ends[1] - ends[0]);
    let now = line.offset(|t| size * change.at(way(t)));
    Ok((now.ok_or(WheelError::BadValue("hand_line"))?, ends))
}

impl WheelSpec {
    /// The hub and the casing line with their changes, and where the blades
    /// start and end on each.
    pub(crate) fn path(&self) -> Result<Path, WheelError> {
        let sized = self.sized_path()?;
        if self.hand.hub.is_empty() && self.hand.casing.is_empty() {
            return Ok(sized);
        }
        let [hub, casing] = sized.clone();
        let mut path = [
            moved(hub, &self.hand.hub)?,
            moved(casing, &self.hand.casing)?,
        ];
        if self.kind.radial() {
            // The rim cuts both lines at the wheel's own radius.
            for (line, ends) in &mut path {
                let rim = line.at_radius(self.back_tip / 2.0);
                ends[1] = rim.ok_or(WheelError::BadValue("hand_line"))?;
            }
        }
        if self.passes(&sized, &path) {
            Ok(path)
        } else {
            Err(WheelError::BadValue("hand_line"))
        }
    }

    /// Whether the flow still finds its way: no line turns back or leaves
    /// the wheel, and the casing stays over the hub.
    fn passes(&self, sized: &Path, path: &Path) -> bool {
        let radial = self.kind.radial();
        ways().all(|t| {
            let [hub, casing] = [&path[0], &path[1]].map(|(line, _)| line.at(t));
            let [old_hub, old_casing] = [&sized[0], &sized[1]].map(|(line, _)| line.at(t));
            let runs = |now: &[DVec2; 3], old: &[DVec2; 3]| now[1].dot(old[1]) > 0.0;
            let room = (old_casing[0] - old_hub[0]).normalize_or_zero();
            let left = (casing[0] - hub[0]).dot(room);
            runs(&hub, &old_hub)
                && runs(&casing, &old_casing)
                && left > NARROWEST * old_casing[0].distance(old_hub[0])
                && hub[0].x > self.bore / 2.0
                && (!radial || hub[0].y > 0.0)
        })
    }

    /// The changes of the blade angle, signed for the camber surface.
    pub(crate) fn angle_changes(&self) -> Result<[Option<Change>; 3], WheelError> {
        if self.fibres == Fibres::Radial {
            // Its sections stand radially: the angle is not free.
            return Ok([None, None, None]);
        }
        let sense = self.back_sense();
        let (angles, courses) = (self.angles(), self.courses(&self.path()?));
        let made = [0, 1, 2].map(|k| {
            let signed = self.hand.angles[k].iter().map(|&[w, by]| [w, sense * by]);
            let change = curve(&signed.collect(), false, "hand_angle")?;
            if let Some(change) = &change {
                let steep = |w: f64| courses[k].angle(angles[k], w) + change.at(w);
                if ways().any(|w| steep(w).abs() > STEEPEST) {
                    return Err(WheelError::BadValue("hand_angle"));
                }
            }
            Ok(change)
        });
        let [a, b, c] = made;
        Ok([a?, b?, c?])
    }

    pub(crate) fn thickness_changes(&self) -> Result<[Option<Change>; 2], WheelError> {
        let made = [0, 1].map(|k| {
            let change = curve(&self.hand.thickness[k], false, "hand_thickness")?;
            let thin = |c: &Change| ways().any(|w| 1.0 + c.at(w) < THINNEST);
            match change {
                Some(c) if thin(&c) => Err(WheelError::BadValue("hand_thickness")),
                c => Ok(c),
            }
        });
        let [a, b] = made;
        Ok([a?, b?])
    }

    /// The line as it would be without its points.
    fn sized_line(&self, line: Line) -> Result<(Meridian, [f64; 2]), WheelError> {
        let [hub, casing] = self.sized_path()?;
        Ok(if line == Line::Hub { hub } else { casing })
    }

    /// The angle (rad, positive as at the back) or the thickness (mm) at a
    /// way along the blade, as sized.
    fn sized_value(&self, line: Line, way: f64) -> f64 {
        match line {
            Line::Angle(k) => {
                // Lines that cannot be drawn are refused before this is asked for.
                let Ok(path) = self.path().or_else(|_| self.sized_path()) else {
                    return 0.0;
                };
                self.back_sense() * self.courses(&path)[k].angle(self.angles()[k], way)
            }
            Line::Thickness(k) => {
                let sized = self.blade_thickness([None, None]);
                2.0 * sized.half(way, k as f64)
            }
            Line::Hub | Line::Casing => 0.0,
        }
    }

    /// The curve, what it was as sized, and its points.
    pub fn drawn(&self, line: Line) -> Result<Drawn, WheelError> {
        let points = self.hand.of(line);
        if matches!(line, Line::Hub | Line::Casing) {
            let (old, ends) = self.sized_line(line)?;
            let (now, _) = moved((old.clone(), ends), points)?;
            let along = |way: f64| ends[0] + (ends[1] - ends[0]) * way;
            let at = |m: &Meridian, way: f64| {
                let p = m.point(along(way));
                [p.y, p.x]
            };
            return Ok(Drawn {
                sized: ways().map(|w| at(&old, w)).collect(),
                now: ways().map(|w| at(&now, w)).collect(),
                points: points.iter().map(|p| at(&now, p[0])).collect(),
            });
        }
        let name = match line {
            Line::Angle(_) => "hand_angle",
            _ => "hand_thickness",
        };
        let change = curve(points, false, name)?;
        let value = |way: f64, by: f64| {
            let sized = self.sized_value(line, way);
            let now = match line {
                Line::Angle(_) => sized + by,
                _ => sized * (1.0 + by),
            };
            [way, now]
        };
        let by = |way: f64| change.as_ref().map_or(0.0, |c| c.at(way));
        Ok(Drawn {
            sized: ways().map(|w| value(w, 0.0)).collect(),
            now: ways().map(|w| value(w, by(w))).collect(),
            points: points.iter().map(|&[w, by]| value(w, by)).collect(),
        })
    }

    /// The point `[way, change]` that takes the curve to `to`, in the terms
    /// of [`Drawn`].
    fn change_to(&self, line: Line, to: [f64; 2]) -> Result<[f64; 2], WheelError> {
        match line {
            Line::Hub | Line::Casing => {
                let (old, ends) = self.sized_line(line)?;
                let q = DVec2::new(to[1], to[0]);
                let t = old.closest(q);
                let [p, d, _] = old.at(t);
                let by = d.normalize_or_zero().perp_dot(q - p);
                let way = (t - ends[0]) / (ends[1] - ends[0]);
                Ok([way, by / old.length(ends[0], ends[1])])
            }
            Line::Angle(_) => Ok([to[0], to[1] - self.sized_value(line, to[0])]),
            Line::Thickness(_) => Ok([to[0], to[1] / self.sized_value(line, to[0]) - 1.0]),
        }
    }

    /// Moves the point `index` to `to`; it stays between its neighbours.
    pub fn put_point(&mut self, line: Line, index: usize, to: [f64; 2]) -> Result<(), WheelError> {
        let [way, by] = self.change_to(line, to)?;
        let points = self.hand.of_mut(line);
        if index >= points.len() || !(way.is_finite() && by.is_finite()) {
            return Err(WheelError::BadValue("hand_point"));
        }
        let least = index.checked_sub(1).map_or(0.0, |k| points[k][0]) + APART;
        let most = points.get(index + 1).map_or(1.0, |p| p[0]) - APART;
        points[index] = [way.max(least).min(most), by];
        Ok(())
    }

    /// One more point in the widest gap, on the curve as it is; its number.
    pub fn add_point(&mut self, line: Line) -> Result<usize, WheelError> {
        let points = self.hand.of(line);
        let flat = matches!(line, Line::Hub | Line::Casing);
        let change = curve(points, flat, "hand_point")?;
        let ways: Vec<f64> = std::iter::once(0.0)
            .chain(points.iter().map(|p| p[0]))
            .chain([1.0])
            .collect();
        let gaps = ways.windows(2).map(|w| w[1] - w[0]).enumerate();
        let widest = gaps.max_by(|a, b| a.1.total_cmp(&b.1));
        let (index, gap) = widest.ok_or(WheelError::BadValue("hand_point"))?;
        if points.len() >= MOST || gap < 2.0 * APART {
            return Err(WheelError::BadValue("hand_point"));
        }
        let way = ways[index] + 0.5 * gap;
        let by = change.map_or(0.0, |c| c.at(way));
        self.hand.of_mut(line).insert(index, [way, by]);
        Ok(index)
    }

    /// How the blade stands.
    pub fn stance(&self) -> Result<Stance, WheelError> {
        let camber = self.camber(self.path()?)?;
        let sense = if self.clockwise { -1.0 } else { 1.0 };
        Ok(Stance {
            wrap: camber.wrap().map(f64::abs),
            lean: [0.0, 1.0].map(|m| sense * camber.lean_at(m)),
        })
    }
}

/// Angles in rad that tell how a blade stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    /// How far it runs round the axis at the hub, half way and at the tip.
    pub wrap: [f64; 3],
    /// Of the front and the back edge from the shortest way hub to tip,
    /// positive when the tip runs ahead in the sense of rotation.
    pub lean: [f64; 2],
}

#[cfg(test)]
mod tests;
