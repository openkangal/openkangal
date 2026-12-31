// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who decides how long a bend is laid flat (docs/design/sheetmetal-core.md
//! §2): the K factor typed at the bend, then the shop's rows the part holds,
//! then the part's own formula or typed factor, then the DIN rule.

use super::{Sheet, SmFlange, SmFlangeShape};
use crate::body::{Detail, Failure, Word};
use crate::doc::{Document, FeatureKind, SheetMetalParameters, SmKFactor, SmOutside, SmWallOnEdge};
use crate::params::expr::{assign, eval, parse, BareUnits, FormulaError};
use crate::params::{ParamId, ParamKind, ParamRef};
use crate::workshop::{factor, Missing, FACTOR_MOST};
use kangal_kernel::sheet::{KFactor, SheetPart};
use std::f64::consts::{FRAC_PI_2, PI};

/// Up to this R/T the DIN rule puts the neutral layer on the inner face: a
/// bend pressed shut then has no length at all.
const RULE_ENDS: f64 = 0.05;

/// Who decided the K factor of a bend.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SmKBy {
    /// It is typed at the bend.
    Bend,
    /// These rows of the shop.
    Table(Vec<String>),
    /// The part's own formula.
    Formula,
    /// It is typed for the part.
    Part,
    #[default]
    Din,
    /// Nobody: the bend is pressed shut, and the DIN rule gives no length.
    Unknown,
}

/// The K factor of a bend, and who decided it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SmBendK {
    pub k: f64,
    pub by: SmKBy,
}

impl SmBendK {
    /// For the kernel.
    pub(super) fn kernel(&self) -> KFactor {
        KFactor::Value(self.k)
    }

    /// What the feature says of a bend whose length nobody knows.
    pub(super) fn note(&self) -> Option<Failure> {
        (self.by == SmKBy::Unknown).then(|| "warn_sm_bend_length".into())
    }
}

/// The value of the part's own formula for K, of `R`, `T` and the angle `a`
/// the sheet turns.
pub fn formula_k(text: &str, radius: f64, thickness: f64, angle: f64) -> Result<f64, Failure> {
    let refused = |detail: Vec<Word>| Failure {
        key: "err_sm_k_formula",
        detail: Some(Detail(detail)),
    };
    let names = ["R", "T", "a"];
    let known = |name: &str| {
        let at = names.iter().position(|n| *n == name)?;
        Some(ParamRef::User(ParamId(at as u64)))
    };
    let value = |r: &ParamRef| match r {
        ParamRef::User(ParamId(0)) => Ok((radius, ParamKind::Length)),
        ParamRef::User(ParamId(1)) => Ok((thickness, ParamKind::Length)),
        _ => Ok((angle, ParamKind::Angle)),
    };
    let bare = BareUnits::FORMULA;
    let read = || -> Result<f64, FormulaError> {
        assign(
            eval(&parse(text, &known)?, &value, bare)?,
            ParamKind::Real,
            bare,
        )
    };
    let k = read().map_err(|why| refused(vec![Word::Formula(why)]))?;
    match (0.0..=FACTOR_MOST).contains(&k) {
        true => Ok(k),
        false => Err(refused(vec![Word::Raw(format!("K = {k:.4}"))])),
    }
}

/// The rows say nothing of this bend.
fn no_row(p: &SheetMetalParameters, why: Missing, radius: f64, angle: f64) -> Failure {
    Failure {
        key: match why {
            Missing::Sheet => "err_sm_table_sheet",
            Missing::Beyond => "err_sm_table_beyond",
            Missing::Between => "err_sm_table_between",
        },
        detail: Some(Detail(vec![Word::Raw(format!(
            "T {:.3} mm, R {radius:.3} mm, {:.1}°",
            p.thickness,
            angle.to_degrees()
        ))])),
    }
}

/// The K factor of a bend of inside radius `radius` that turns the sheet by
/// `angle` (radians); `own`: the one typed at the bend.
pub fn bend_k(
    p: &SheetMetalParameters,
    own: Option<SmKFactor>,
    radius: f64,
    angle: f64,
) -> Result<SmBendK, Failure> {
    let made = |k: f64, by: SmKBy| Ok(SmBendK { k, by });
    let din = || {
        let k = KFactor::din(radius, p.thickness);
        match radius <= RULE_ENDS * p.thickness {
            true => made(k, SmKBy::Unknown),
            false => made(k, SmKBy::Din),
        }
    };
    match own {
        Some(SmKFactor::Value(k)) => return made(k, SmKBy::Bend),
        Some(SmKFactor::Din) => return din(),
        None => {}
    }
    if let Some(table) = &p.bends {
        match factor(&table.rows, table.between, p.thickness, radius, angle) {
            Ok(found) => return made(found.k, SmKBy::Table(found.rows)),
            Err(why) if table.outside == SmOutside::Refuse => {
                return Err(no_row(p, why, radius, angle));
            }
            Err(_) => {}
        }
    }
    if let Some(text) = &p.k_formula {
        return made(formula_k(text, radius, p.thickness, angle)?, SmKBy::Formula);
    }
    match p.k_factor {
        SmKFactor::Value(k) => made(k, SmKBy::Part),
        SmKFactor::Din => din(),
    }
}

/// The K factor of the bends a Wall On Edge makes, for its dialog.
pub fn wall_k(p: &SheetMetalParameters, x: &SmWallOnEdge) -> Result<SmBendK, Failure> {
    bend_k(p, x.k_factor, x.radius.unwrap_or(p.bend_radius), x.turn())
}

/// The K factor of the bends a Flange, Hem or Tear Drop makes.
pub fn flange_k(p: &SheetMetalParameters, x: &SmFlange) -> Result<SmBendK, Failure> {
    let radius = x.bend_radius(p);
    let (turn, _) = super::flange::flange_turn(x, radius)?;
    bend_k(p, flange_own(p, x)?, radius, turn)
}

/// The K factor typed at a flange or hem, or the one that gives the flat length
/// measured for it.
fn flange_own(p: &SheetMetalParameters, x: &SmFlange) -> Result<Option<SmKFactor>, Failure> {
    let Some(length) = x.flat_length.filter(|_| x.shape == SmFlangeShape::Hem) else {
        return Ok(x.k_factor);
    };
    let radius = x.bend_radius(p);
    let (turn, _) = super::flange::flange_turn(x, radius)?;
    let k = (length / turn - radius) / p.thickness;
    match (-1e-9..=FACTOR_MOST).contains(&k) {
        true => Ok(Some(SmKFactor::Value(k.max(0.0)))),
        false => Err(Failure {
            key: "err_sm_hem_flat",
            detail: Some(Detail(vec![Word::Raw(format!(
                "{:.3} ... {:.3} mm",
                turn * radius,
                turn * (radius + FACTOR_MOST * p.thickness)
            ))])),
        }),
    }
}

/// The K factor of the bends of a Bend From Flat.
pub fn flat_bend_k(
    p: &SheetMetalParameters,
    x: &super::SmBendFromFlat,
) -> Result<SmBendK, Failure> {
    line_k(p, x, x.angle)
}

/// The K factor of the bend a line with this angle makes.
pub(super) fn line_k(
    p: &SheetMetalParameters,
    x: &super::SmBendFromFlat,
    angle: f64,
) -> Result<SmBendK, Failure> {
    bend_k(p, x.k_factor, x.radius.unwrap_or(p.bend_radius), PI - angle)
}

/// Who decided the K factor of each bend of `sheet`, in the order of its
/// records.
pub fn bend_factors(doc: &Document, sheet: &Sheet) -> Vec<SmBendK> {
    let Ok(p) = super::parameters(doc) else {
        return Vec::new();
    };
    let own = |feature| match &doc.feature(feature)?.kind {
        FeatureKind::SmWallOnEdge(x) => x.k_factor,
        FeatureKind::SmFlange(x) => flange_own(p, x).unwrap_or(x.k_factor),
        FeatureKind::SmBendFromFlat(x) => x.k_factor,
        _ => None,
    };
    let part: &SheetPart = &sheet.part;
    let bends = part.bends.iter().zip(&sheet.names.bends);
    bends
        .map(|(b, by)| {
            let said = bend_k(p, own(by.feature), b.radius, b.angle);
            SmBendK {
                k: b.k,
                by: said.map(|s| s.by).unwrap_or_default(),
            }
        })
        .collect()
}

/// Are the rows and the formula a part holds sound? Said before anything is
/// bent with them.
pub(super) fn check(p: &SheetMetalParameters) -> Result<(), Failure> {
    if let Some(table) = &p.bends {
        if table.rows.iter().any(|r| r.factor().is_err()) {
            return Err("err_sm_table_row".into());
        }
    }
    match &p.k_formula {
        Some(text) => formula_k(text, p.bend_radius, p.thickness, FRAC_PI_2).map(|_| ()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::SmBendTable;
    use crate::workshop::{allowance, BendRow, Way};

    fn part(rows: Vec<BendRow>) -> SheetMetalParameters {
        SheetMetalParameters {
            bends: (!rows.is_empty()).then(|| SmBendTable {
                rows,
                ..SmBendTable::default()
            }),
            ..SheetMetalParameters::new()
        }
    }

    fn row(radius: f64, angle: f64, way: Way, value: f64) -> BendRow {
        BendRow {
            id: "a".into(),
            thickness: 2.0,
            radius,
            angle,
            way,
            value,
            ..BendRow::default()
        }
    }

    #[test]
    fn the_bend_goes_before_the_table_and_the_table_before_the_part() {
        let mut p = part(vec![row(4.0, 90.0, Way::Factor, 0.55)]);
        p.k_formula = Some("0.3 + 0.01 * R / T".into());
        let by = |p: &SheetMetalParameters, own| bend_k(p, own, 4.0, FRAC_PI_2).unwrap();
        assert_eq!(by(&p, Some(SmKFactor::Value(0.2))).by, SmKBy::Bend);
        let table = by(&p, None);
        assert_eq!((table.k, table.by), (0.55, SmKBy::Table(vec!["a".into()])));
        p.bends = None;
        let own = by(&p, None);
        assert!((own.k - 0.32).abs() < 1e-12);
        assert_eq!(own.by, SmKBy::Formula);
        p.k_formula = None;
        assert_eq!(by(&p, None).by, SmKBy::Din);
        p.k_factor = SmKFactor::Value(0.4);
        assert_eq!(by(&p, None).by, SmKBy::Part);
    }

    #[test]
    fn a_bend_beyond_the_rows_is_refused_or_follows_the_part() {
        let mut p = part(vec![row(4.0, 90.0, Way::Factor, 0.42)]);
        let refused = bend_k(&p, None, 6.0, FRAC_PI_2).unwrap_err();
        assert_eq!(refused.key, "err_sm_table_beyond");
        p.bends.as_mut().unwrap().outside = SmOutside::Part;
        assert_eq!(bend_k(&p, None, 6.0, FRAC_PI_2).unwrap().by, SmKBy::Din);
    }

    #[test]
    fn a_shut_hem_has_a_length_only_when_the_shop_typed_one() {
        let bare = bend_k(&part(Vec::new()), None, 0.01, PI).unwrap();
        assert_eq!((bare.k, &bare.by), (0.0, &SmKBy::Unknown));
        assert!(bare.note().is_some());
        let p = part(vec![row(0.0, 180.0, Way::Length, 0.86)]);
        let typed = bend_k(&p, None, 0.01, PI).unwrap();
        assert!((allowance(2.0, 0.01, PI, typed.k) - 0.86).abs() < 1e-9);
        assert!(typed.note().is_none());
    }

    #[test]
    fn a_formula_knows_its_units_and_its_range() {
        let k = formula_k("0.3 + 0.1 * a / 90 deg", 4.0, 2.0, FRAC_PI_2).unwrap();
        assert!((k - 0.4).abs() < 1e-12);
        for wrong in ["R", "R / T", "0.4 * x", ""] {
            let why = formula_k(wrong, 4.0, 2.0, FRAC_PI_2).unwrap_err();
            assert_eq!(why.key, "err_sm_k_formula", "{wrong}");
        }
    }
}
