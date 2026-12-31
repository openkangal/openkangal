// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values that differ from place to place (docs/design/values-by-place.md):
//! told by a formula of the place or by values at points. They multiply the one
//! number of what they belong to.

use super::PointAxes;
use crate::i18n::Lang;
use crate::params::expr::{eval, parse, BareUnits, Dim, Expr, FormulaError};
use crate::params::{ParamId, ParamKind, ParamRef};
use crate::units::Quantity;
use glam::DVec3;
use kangal_field::scattered::{bounds, How, Scattered};
use serde::{Deserialize, Serialize};

/// What a formula may name: the place along the three directions, how far it is
/// from the third one, and the way round it.
pub const NAMES: [&str; 5] = ["x", "y", "z", "r", "angle"];
/// More rows are refused.
pub const MOST_POINTS: usize = 100_000;
/// A place farther from every point than so many times what the points are apart
/// is beyond them.
const REACH: f64 = 2.0;
/// A box of points this close to a wrong unit is one.
const LIKE: f64 = 0.2;

/// How values go on between points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spreading {
    /// That of the nearest one.
    Nearest,
    /// A mean of those around, the nearer the more.
    #[default]
    Distance,
    /// Straight, in triangles between points of one plane.
    Linear,
    /// A smooth surface through all of them.
    Smooth,
}

impl Spreading {
    pub const ALL: [Spreading; 4] = [
        Spreading::Distance,
        Spreading::Linear,
        Spreading::Smooth,
        Spreading::Nearest,
    ];
    /// Text keys, in the order of [`Spreading::ALL`].
    pub const KEYS: &'static [&'static str] = &[
        "ana_spread_distance",
        "ana_spread_linear",
        "ana_spread_smooth",
        "ana_spread_nearest",
    ];

    pub fn index(self) -> usize {
        Spreading::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn how(self) -> How {
        match self {
            Spreading::Nearest => How::Nearest,
            Spreading::Distance => How::Distance,
            Spreading::Linear => How::Linear,
            Spreading::Smooth => How::Smooth,
        }
    }
}

/// What holds where no point is near.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffPoints {
    /// The study is not computed.
    #[default]
    Refused,
    /// The value of the nearest point.
    Nearest,
    /// 0.
    Nothing,
}

impl OffPoints {
    pub const ALL: [OffPoints; 3] = [OffPoints::Refused, OffPoints::Nearest, OffPoints::Nothing];
    pub const KEYS: &'static [&'static str] = &[
        "ana_beyond_refused",
        "ana_beyond_nearest",
        "ana_beyond_nothing",
    ];

    pub fn index(self) -> usize {
        OffPoints::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// Where the values come from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum VariesBy {
    /// In the language of the parameters, with [`NAMES`].
    Formula(String),
    /// Each row a place, mm, and the value there.
    Points {
        rows: Vec<[f64; 4]>,
        #[serde(default)]
        between: Spreading,
        #[serde(default)]
        beyond: OffPoints,
    },
}

/// A value for each place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Varies {
    pub by: VariesBy,
    /// The directions places are told along.
    #[serde(default, skip_serializing_if = "PointAxes::is_part")]
    pub axes: PointAxes,
    /// The point they are counted from, mm; absent: the origin of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 3]>,
    /// Of a pressure: the force, N, and the moment about that point, N·m, along
    /// the directions, that it has to come to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sums: Option<[f64; 6]>,
}

/// The values made ready to be asked for.
pub struct Ready {
    source: Source,
    at: DVec3,
    axes: [DVec3; 3],
}

enum Source {
    Formula { expr: Expr, quantity: Quantity },
    Points { all: Scattered, beyond: OffPoints },
}

/// The names of a formula as references: their places in [`NAMES`].
fn named(name: &str) -> Option<ParamRef> {
    let at = NAMES.iter().position(|n| *n == name)?;
    Some(ParamRef::User(ParamId(at as u64)))
}

fn read(text: &str) -> Result<Expr, FormulaError> {
    // A reference in braces would be to something else.
    if text.contains('{') {
        let at = text.chars().take_while(|c| *c != '{').count();
        return Err(FormulaError::UnexpectedChar { at, c: '{' });
    }
    parse(text, &named)
}

/// `expr` at a place, mm, in the unit `quantity` is held in.
fn value(expr: &Expr, p: DVec3, quantity: Quantity) -> Result<f64, FormulaError> {
    let round = [p.x.hypot(p.y), p.y.atan2(p.x)];
    let of = |r: &ParamRef| {
        let ParamRef::User(ParamId(i)) = r else {
            return Err(FormulaError::Domain("="));
        };
        match i {
            0 => Ok((p.x, ParamKind::Length)),
            1 => Ok((p.y, ParamKind::Length)),
            2 => Ok((p.z, ParamKind::Length)),
            3 => Ok((round[0], ParamKind::Length)),
            4 => Ok((round[1], ParamKind::Angle)),
            _ => Err(FormulaError::Domain("=")),
        }
    };
    let (dim, factor) = quantity.dim();
    let bare = BareUnits {
        other: (dim != Dim::REAL).then_some((dim, factor)),
        ..BareUnits::FORMULA
    };
    let v = bare.fit(eval(expr, &of, bare)?, dim);
    match v.dim == dim {
        true => Ok(v.v / factor),
        false => Err(FormulaError::Result {
            expected: dim,
            found: v.dim,
        }),
    }
}

impl Varies {
    pub fn new(by: VariesBy) -> Varies {
        Varies {
            by,
            axes: PointAxes::Part,
            at: None,
            sums: None,
        }
    }

    /// Why its formula cannot be computed for `quantity`, in words. A value that
    /// one place alone does not have is no fault of the formula.
    pub fn problem(&self, quantity: Quantity) -> Option<String> {
        self.fault(quantity).map(|why| why.text(Lang::En))
    }

    /// [`Varies::problem`] before it is put in words.
    fn fault(&self, quantity: Quantity) -> Option<FormulaError> {
        let VariesBy::Formula(text) = &self.by else {
            return None;
        };
        let at = |expr: Expr| value(&expr, DVec3::new(1.0, 2.0, 3.0), quantity);
        match read(text).and_then(at) {
            Ok(_) | Err(FormulaError::Domain(_)) => None,
            Err(why) => Some(why),
        }
    }

    pub(super) fn is_usable(&self, quantity: Quantity) -> bool {
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        let by = match &self.by {
            VariesBy::Formula(_) => self.fault(quantity).is_none(),
            VariesBy::Points { rows, .. } => {
                !rows.is_empty() && rows.len() <= MOST_POINTS && rows.iter().all(|r| finite(r))
            }
        };
        by && self.axes.is_usable()
            && self.at.is_none_or(|p| finite(&p))
            && self.sums.is_none_or(|s| finite(&s))
    }

    /// Ready to give values of `quantity`; `axes` are its directions.
    pub fn ready(&self, axes: [DVec3; 3], quantity: Quantity) -> Result<Ready, String> {
        let source = match &self.by {
            VariesBy::Formula(text) => Source::Formula {
                expr: read(text).map_err(|e| e.text(Lang::En))?,
                quantity,
            },
            VariesBy::Points {
                rows,
                between,
                beyond,
            } => Source::Points {
                all: Scattered::new(rows, between.how(), None).map_err(|e| e.to_string())?,
                beyond: *beyond,
            },
        };
        Ok(Ready {
            source,
            at: self.at.map_or(DVec3::ZERO, DVec3::from),
            axes,
        })
    }

    /// As the stamp of a solution writes it.
    pub fn stamp(&self) -> String {
        format!("varies {self:?}")
    }

    /// In a few words: so many `times` its formula or points.
    pub fn said(&self, times: &str) -> String {
        let own = match &self.by {
            VariesBy::Formula(text) => text.clone(),
            VariesBy::Points { rows, .. } => match rows.len() {
                1 => "1 point".into(),
                n => format!("{n} points"),
            },
        };
        match times {
            "1" => own,
            times => format!("{times} \u{d7} ({own})"),
        }
    }
}

impl Ready {
    /// Where the place `p` of the part is, told along the directions.
    fn told(&self, p: DVec3) -> DVec3 {
        let from = p - self.at;
        DVec3::from(self.axes.map(|a| a.dot(from)))
    }

    /// The value at a place of the part, mm; or why there is none.
    pub fn at(&self, p: DVec3) -> Result<f64, String> {
        let p = self.told(p);
        match &self.source {
            Source::Formula { expr, quantity } => {
                value(expr, p, *quantity).map_err(|e| e.text(Lang::En))
            }
            Source::Points { all, beyond } => {
                let place = p.to_array();
                let (away, nearest) = all.nearest(place);
                let far = all.spacing() > 0.0 && away > REACH * all.spacing();
                let own = all.at(place).filter(|_| !far);
                match (own, beyond) {
                    (Some(v), _) => Ok(v),
                    (None, OffPoints::Nearest) => Ok(nearest),
                    (None, OffPoints::Nothing) => Ok(0.0),
                    (None, OffPoints::Refused) => Err(format!(
                        "no point of its table is near, the nearest is {away:.4} mm away: give \
                         more points, or say what holds beyond them"
                    )),
                }
            }
        }
    }

    /// The unit the places of the table seem to be in, when they are not in mm
    /// as those of the `faces`.
    pub fn other_unit(&self, faces: &[DVec3]) -> Option<&'static str> {
        let Source::Points { all, .. } = &self.source else {
            return None;
        };
        let size = |(low, high): ([f64; 3], [f64; 3])| DVec3::from(high).distance(low.into());
        let places: Vec<[f64; 3]> = faces.iter().map(|p| self.told(*p).to_array()).collect();
        let (table, drawn) = (size(all.bounds()), size(bounds(&places)));
        let units = [("m", 1000.0), ("inches", 25.4)];
        let like = |by: f64| (table * by / drawn - 1.0).abs() < LIKE;
        units.into_iter().find(|u| like(u.1)).map(|u| u.0)
    }
}

#[cfg(test)]
#[path = "varies_tests.rs"]
mod tests;
