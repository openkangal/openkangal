// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the assembly commands leave with the session for the workspace: the
//! request of Reuse Pattern and the settings Multi Instantiation keeps between
//! runs (docs/design/assembly-structure.md).

use crate::asm_constraint::{ConstraintKind, ElementRef};
use crate::asm_follow::PlaceKey;
use crate::own_parts::OwnPart;
use crate::product::ComponentId;
use crate::reference::FramePart;
use crate::standard_part::library::Choice;
use glam::DVec3;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// What Reuse Pattern asks the workspace for (`Live::reuse`).
#[derive(Clone, Debug, PartialEq)]
pub struct ReuseRequest {
    /// The component that shows the patterned part, and its part (leaf).
    pub part: ComponentId,
    pub leaf: u64,
    /// The face picked on it: of the pattern's original or of a copy.
    pub face: crate::naming::FaceName,
    /// The components an instance of each of which goes on every copy.
    pub components: Vec<ComponentId>,
    /// A row in the tree that follows the pattern (asm_follow/), and not
    /// loose copies.
    pub follow: bool,
    /// The constraints between the component and the patterned part are
    /// made again for each new instance, on the copies' elements.
    pub constraints: bool,
}

/// Where Insert at a Position puts the components of the files chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Insertion {
    /// The place of the first one's origin, in the product's frame.
    pub at: DVec3,
    /// Instances of each document.
    pub each: i64,
    /// One after another along X, `gap` mm apart; else all at the place.
    pub beside: bool,
    pub gap: f64,
    /// The first one is fixed in space.
    pub fix: bool,
}

/// What Standard Parts asks the workspace for (`Live::standard`).
#[derive(Clone, Debug, PartialEq)]
pub struct StandardRequest {
    pub parts: Vec<StandardPlace>,
    /// Holes made as wide as the parts need, by a round face of each and
    /// the diameter, mm.
    pub drill: Vec<(ElementRef, f64)>,
}

/// What Standard Parts places.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// A part of the library.
    Standard(Choice),
    /// A part file of the user's own.
    Own(Arc<OwnPart>),
}

/// A standard part and its place.
#[derive(Clone, Debug, PartialEq)]
pub struct StandardPlace {
    pub piece: Piece,
    /// In the product's frame.
    pub at: Transform,
    pub holds: Vec<Hold>,
}

/// A constraint between the new part and what it sits on.
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    pub kind: ConstraintKind,
    /// The axis or plane of the new part's origin.
    pub part: FramePart,
    pub on: ElementRef,
}

/// How the copies of Multi Instantiation lie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    Line,
    /// Rows along a second direction too.
    Grid,
    /// Around an axis.
    Around,
}

impl Layout {
    pub const KEYS: &'static [&'static str] = &[
        "asm_mi_layout_line",
        "asm_mi_layout_grid",
        "asm_mi_layout_around",
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        [Layout::Line, Layout::Grid, Layout::Around][i.min(2)]
    }
}

/// What Multi Instantiation uses, kept between runs for Fast Multi
/// Instantiation (the "Define as default" choice).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MultiSettings {
    pub layout: Layout,
    /// New instances made (in a grid: in the first row).
    pub count: i64,
    /// Spacing between two neighbours, mm.
    pub spacing: f64,
    /// 0, 1, 2: the product's X, Y, Z.
    pub axis: usize,
    pub reverse: bool,
    /// The spacing (or the angle) is the whole length instead, shared out.
    pub total: bool,
    /// A grid's rows beside the first, how far apart and along which axis.
    pub rows: i64,
    pub row_spacing: f64,
    pub row_axis: usize,
    pub row_reverse: bool,
    /// Around an axis: the angle, radians.
    pub angle: f64,
    /// Around an axis: the copies turn with it.
    pub turned: bool,
}

impl Default for MultiSettings {
    fn default() -> Self {
        MultiSettings {
            layout: Layout::Line,
            count: 2,
            spacing: 100.0,
            axis: 0,
            reverse: false,
            total: false,
            rows: 1,
            row_spacing: 100.0,
            row_axis: 1,
            row_reverse: false,
            angle: std::f64::consts::TAU,
            turned: true,
        }
    }
}

/// The most copies made at once.
pub const MOST_COPIES: i64 = 1000;

fn along(axis: usize, reverse: bool) -> DVec3 {
    let d = match axis {
        1 => DVec3::Y,
        2 => DVec3::Z,
        _ => DVec3::X,
    };
    if reverse {
        -d
    } else {
        d
    }
}

impl MultiSettings {
    /// The direction the copies go, in the product's frame.
    pub fn direction(&self) -> DVec3 {
        along(self.axis, self.reverse)
    }

    /// The motions that take the component, whose place is `at`, to each
    /// copy, in the product's frame. `picked` is the line of an element
    /// chosen instead of the product's axis: a point of it and its
    /// direction.
    pub fn motions(
        &self,
        at: DVec3,
        picked: Option<(DVec3, DVec3)>,
    ) -> Result<Vec<Transform>, &'static str> {
        let places = self.places(at, picked)?;
        Ok(places.into_iter().map(|(_, motion)| motion).collect())
    }

    /// [`MultiSettings::motions`] with the place of each: its count along
    /// the row and across it from the component.
    pub fn places(
        &self,
        at: DVec3,
        picked: Option<(DVec3, DVec3)>,
    ) -> Result<Vec<(PlaceKey, Transform)>, &'static str> {
        let (origin, dir) = match picked {
            Some((o, d)) => {
                let d = d.try_normalize().ok_or("err_asm_mi_direction")?;
                (o, if self.reverse { -d } else { d })
            }
            None => (DVec3::ZERO, self.direction()),
        };
        let count = self.count.clamp(1, MOST_COPIES);
        if self.layout == Layout::Around {
            if self.angle.abs() < 1e-9 {
                return Err("err_asm_mi_angle");
            }
            // A whole turn is shared by the component and its copies; a
            // part of one ends with the last copy.
            let full = (self.angle.abs() - std::f64::consts::TAU).abs() < 1e-9;
            let step = match (self.total, full) {
                (true, true) => self.angle / (count + 1) as f64,
                (true, false) => self.angle / count as f64,
                (false, true) => return Err("err_asm_mi_angle"),
                (false, false) => self.angle,
            };
            return (1..=count)
                .map(|k| {
                    let turn = Transform::rotation(origin, dir, step * k as f64)
                        .ok_or("err_asm_mi_direction")?;
                    let motion = if self.turned {
                        turn
                    } else {
                        Transform::translation(turn.point(at) - at)
                    };
                    Ok(([k as u32, 0], motion))
                })
                .collect();
        }
        if self.spacing == 0.0 {
            return Err("err_asm_mi_spacing");
        }
        let share = |v: f64, n: i64| if self.total { v / n as f64 } else { v };
        let step = dir * share(self.spacing, count);
        let mut rows = vec![DVec3::ZERO];
        if self.layout == Layout::Grid {
            let n = self.rows.clamp(1, MOST_COPIES);
            if (count + 1) * (n + 1) - 1 > MOST_COPIES {
                return Err("err_asm_mi_many");
            }
            let across = along(self.row_axis, self.row_reverse);
            if self.row_spacing == 0.0 {
                return Err("err_asm_mi_spacing");
            }
            if across.cross(dir).length() < 1e-9 {
                return Err("err_asm_mi_parallel");
            }
            let row = across * share(self.row_spacing, n);
            rows.extend((1..=n).map(|k| row * k as f64));
        }
        Ok((0u32..)
            .zip(rows)
            .flat_map(|(j, r)| (0..=count).map(move |k| ([k as u32, j], r + step * k as f64)))
            .skip(1)
            .map(|(key, v)| (key, Transform::translation(v)))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bolts of a flange: six on a 90 mm circle about Z, then the same
    /// kept upright, then a plate's grid with whole lengths.
    #[test]
    fn copies_go_round_a_flange_and_over_a_plate() {
        let at = DVec3::new(45.0, 0.0, 12.0);
        let mut s = MultiSettings {
            layout: Layout::Around,
            count: 5,
            axis: 2,
            total: true,
            ..Default::default()
        };
        let turned = s.motions(at, None).unwrap();
        assert_eq!(turned.len(), 5);
        let half = turned[2].point(at);
        assert!((half - DVec3::new(-45.0, 0.0, 12.0)).length() < 1e-9);
        assert!((turned[2].direction(DVec3::X) + DVec3::X).length() < 1e-9);
        s.turned = false;
        let kept = s.motions(at, None).unwrap();
        assert!((kept[2].point(at) - half).length() < 1e-9);
        assert!((kept[2].direction(DVec3::X) - DVec3::X).length() < 1e-12);
        // About the axis of a bore beside the origin.
        let bore = Some((DVec3::new(45.0, 30.0, 0.0), DVec3::Z));
        let about = s.motions(at, bore).unwrap();
        assert!((about[2].point(at) - DVec3::new(45.0, 60.0, 12.0)).length() < 1e-9);

        let mut grid = MultiSettings {
            layout: Layout::Grid,
            count: 3,
            spacing: 120.0,
            total: true,
            rows: 2,
            row_spacing: 50.0,
            ..Default::default()
        };
        let made = grid.motions(at, None).unwrap();
        assert_eq!(made.len(), 11);
        let last = made[10].translation;
        assert!((last - DVec3::new(120.0, 50.0, 0.0)).length() < 1e-9);
        grid.row_axis = 0;
        assert_eq!(grid.motions(at, None), Err("err_asm_mi_parallel"));
    }
}
