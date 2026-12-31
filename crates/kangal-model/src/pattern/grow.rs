// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tools of a pattern's copies: the original's moved, the same built
//! again with its limits found at the place, or one with sizes of its own
//! (docs/design/pattern-copies.md, section "Sizes that change").

use super::{copy_of, kept_tool, number_of, table, CopyAt, Object, Piece, What};
use crate::body::{Body, Detail, Failure, Word};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, GrowWay, Growth, Places};
use crate::params::expr::{self, BareUnits, FormulaError};
use crate::params::{ParamKind, ParamRef};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How the copies get their tools.
#[derive(Default)]
pub(super) struct CopyTools {
    pub keep_specs: bool,
    /// Tools with sizes of their own, by copy and piece.
    own: BTreeMap<(u32, usize), Body>,
}

impl CopyTools {
    /// The tool of piece `index` at the copy `c`.
    #[allow(clippy::too_many_arguments)]
    pub fn at(
        &self,
        doc: &Document,
        built: &Build,
        (index, piece): (usize, &Piece),
        tool: &Body,
        feature: FeatureId,
        c: &CopyAt,
        input: &Body,
    ) -> Result<Body, Failure> {
        if let Some(own) = self.own.get(&(c.number, index)) {
            return Ok(own.clone());
        }
        if self.keep_specs {
            return kept_tool(doc, built, piece, feature, c, input);
        }
        Ok(copy_of(tool, feature, c.number, &c.transform))
    }
}

/// Where a copy stands in its pattern, counted from the original.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Standing {
    number: u32,
    /// Along the first direction, and along the second.
    i: i64,
    j: i64,
    /// Of all the copies, the first direction first.
    all: i64,
    count: u32,
}

/// The cell of copy `number`: [`number_of`] the other way round, 1 being the
/// original.
fn cell_of(number: u32, original: u32) -> u32 {
    if number <= 1 {
        return original;
    }
    let below = number.saturating_sub(2);
    if below < original {
        below
    } else {
        number.saturating_sub(1)
    }
}

fn standing(kind: &FeatureKind, number: u32, count: u32) -> Option<Standing> {
    let (row, original) = match kind {
        FeatureKind::RectPattern(p) => {
            let n = p.first.layout().ok()?.0;
            (n, (p.first.row - 1) + (p.second.row - 1) * n)
        }
        FeatureKind::CircPattern(p) => {
            let n = p.layout().ok()?.0;
            (n, (p.row - 1) + (p.crown.row - 1) * n)
        }
        _ => (u32::MAX, 0),
    };
    let cell = cell_of(number, original);
    debug_assert!(number <= 1 || number_of(cell, original) == number);
    let at = |c: u32| (i64::from(c % row), i64::from(c / row));
    let ((i, j), (i0, j0)) = (at(cell), at(original));
    Some(Standing {
        number,
        i: i - i0,
        j: j - j0,
        all: i64::from(cell) - i64::from(original),
        count,
    })
}

/// The value of a size at a copy, `v0` the original's.
fn value(g: &Growth, s: &Standing, v0: f64, kind: ParamKind) -> Result<f64, Failure> {
    let k = if g.columns { s.i } else { s.all };
    Ok(match &g.way {
        GrowWay::By(d) => v0 + k as f64 * d,
        GrowWay::Times(q) => v0 * q.powi(k as i32),
        GrowWay::List(list) => {
            let at = match g.columns {
                true if k == 0 => return Ok(v0),
                true => k.unsigned_abs() as usize - 1,
                false => s.number.saturating_sub(2) as usize,
            };
            *list
                .get(at)
                .or(list.last())
                .ok_or(Failure::from("err_pattern_size_list"))?
        }
        GrowWay::Formula(text) => formula(text, s, k, v0, kind).map_err(|e| Failure {
            key: "err_pattern_size_formula",
            detail: Some(Detail(vec![Word::Formula(e)])),
        })?,
    })
}

/// `text` over `k`, `n`, `i`, `j` and `v0`.
fn formula(
    text: &str,
    s: &Standing,
    k: i64,
    v0: f64,
    kind: ParamKind,
) -> Result<f64, FormulaError> {
    const NAMES: [&str; 5] = ["k", "n", "i", "j", "v0"];
    // Names of the formula alone, not parameters of the part.
    let own = |name: &str| {
        let known = NAMES.contains(&name);
        known.then(|| ParamRef::feature(FeatureId(u64::MAX), name))
    };
    let e = expr::parse(text, &own)?;
    let given = |r: &ParamRef| {
        let ParamRef::Feature { path, .. } = r else {
            return Err(FormulaError::Empty);
        };
        Ok(match path.as_str() {
            "k" => (k as f64, ParamKind::Real),
            "n" => (f64::from(s.count), ParamKind::Real),
            "i" => (s.i as f64, ParamKind::Real),
            "j" => (s.j as f64, ParamKind::Real),
            "v0" => (v0, kind),
            other => return Err(FormulaError::UnknownName(other.to_owned())),
        })
    };
    let q = expr::eval(&e, &given, BareUnits::FORMULA)?;
    expr::assign(q, kind, BareUnits::FORMULA)
}

/// The sizes copy `number` has: those of the rules, then those of its row in
/// the table of places.
fn sizes(
    doc: &Document,
    kind: &FeatureKind,
    rows: &[table::Row],
    number: u32,
    count: u32,
) -> Result<Vec<(ParamRef, f64)>, Failure> {
    let mut out: Vec<(ParamRef, f64)> = Vec::new();
    let growths = kind.copy_rules().map_or(&[][..], |r| r.sizes.as_slice());
    if !growths.is_empty() {
        let s = standing(kind, number, count).ok_or("err_pattern_size_gone")?;
        for g in growths {
            let target = ParamRef::feature(g.feature, g.path.clone());
            let (v0, unit) = doc.param_value(&target).ok_or("err_pattern_size_gone")?;
            let v = value(g, &s, v0, unit)?;
            if v != v0 {
                out.push((target, v));
            }
        }
    }
    if let Some(row) = rows.iter().find(|r| r.number as u32 + 1 == number) {
        for (target, v) in &row.sizes {
            out.retain(|o| o.0 != *target);
            out.push((target.clone(), *v));
        }
    }
    Ok(out)
}

/// The part with the sizes of one copy.
fn resized(doc: &Document, sizes: &[(ParamRef, f64)]) -> Result<Document, Failure> {
    let mut own = doc.clone();
    for (target, v) in sizes {
        if own.param_value(target).map(|p| p.0) == Some(*v) {
            continue;
        }
        own.set_param_value(target, *v).map_err(|e| Failure {
            key: "err_pattern_size_value",
            detail: Some(Detail::raw(e.text(crate::i18n::Lang::default()))),
        })?;
    }
    Ok(own)
}

/// Is `feature`, or the sketch it is made of, another one in `own`?
fn differs(doc: &Document, own: &Document, feature: FeatureId) -> bool {
    let kind = |d: &Document, id| d.feature(id).map(|f| f.kind.clone());
    let sketch = doc.feature(feature).and_then(|f| f.kind.profile_sketch());
    kind(doc, feature) != kind(own, feature) || sketch.is_some_and(|s| kind(doc, s) != kind(own, s))
}

/// The tools of the copies, and the copies left out because their sizes make
/// no tool, each with why. Copies with equal sizes share the tool.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    object: &Object,
    keep_specs: bool,
    feature: FeatureId,
    copies: &mut Vec<CopyAt>,
    input: &Body,
) -> Result<(CopyTools, Option<Failure>), Failure> {
    let mut tools = CopyTools {
        keep_specs,
        ..CopyTools::default()
    };
    let rows = match kind {
        FeatureKind::UserPattern(p) => match &p.places {
            Some(Places::Table(t)) => table::read(doc, &t.text)?.rows,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let grows = kind.copy_rules().is_some_and(|r| !r.sizes.is_empty());
    if !grows && rows.iter().all(|r| r.sizes.is_empty()) {
        return Ok((tools, None));
    }
    let Object::Features(pieces) = object else {
        return Err("err_pattern_size_solid".into());
    };
    let count = kind.pattern_count().unwrap_or(copies.len() as u32 + 1);
    // By the sizes: the part that has them and the tools made of it.
    type Shared = Vec<(Vec<(ParamRef, f64)>, Vec<Option<Arc<Body>>>)>;
    let mut shared: Shared = Vec::new();
    let mut left: Vec<Detail> = Vec::new();
    let mut kept = Vec::with_capacity(copies.len());
    for c in copies.iter() {
        let made = (|| {
            let sizes = sizes(doc, kind, &rows, c.number, count)?;
            if sizes.is_empty() {
                return Ok(Vec::new());
            }
            if !keep_specs {
                if let Some((_, raw)) = shared.iter().find(|s| s.0 == sizes) {
                    return Ok(moved(pieces, raw, feature, c));
                }
            }
            let own = resized(doc, &sizes)?;
            let mut raw = Vec::with_capacity(pieces.len());
            for piece in pieces {
                if !differs(doc, &own, piece.source) {
                    raw.push(None);
                    continue;
                }
                if !matches!(piece.what, What::Tool { .. })
                    || super::changes::by_change(
                        &doc.feature(piece.source).ok_or("err_ref_missing")?.kind,
                    )
                {
                    return Err(super::named(doc, "err_pattern_size_kind", piece.source));
                }
                raw.push(Some(if keep_specs {
                    Arc::new(kept_tool(&own, built, piece, feature, c, input)?)
                } else {
                    crate::build::tool_alone(&own, built, piece.source)?
                }));
            }
            if keep_specs {
                // Made at the place already.
                let own = raw.into_iter().enumerate();
                return Ok(own.filter_map(|(k, t)| Some((k, (*t?).clone()))).collect());
            }
            let made = moved(pieces, &raw, feature, c);
            shared.push((sizes, raw));
            Ok::<_, Failure>(made)
        })();
        match made {
            Ok(own) => {
                let own = own.into_iter();
                tools.own.extend(own.map(|(k, t)| ((c.number, k), t)));
                kept.push(*c);
            }
            Err(why) => left.push(reason(c.number, why)),
        }
    }
    if kept.is_empty() && !copies.is_empty() {
        return Err(Failure {
            key: "err_pattern_sizes",
            detail: Some(Detail::join(left, "; ")),
        });
    }
    *copies = kept;
    let note = (!left.is_empty()).then(|| Failure {
        key: "warn_pattern_sizes",
        detail: Some(Detail::join(left, "; ")),
    });
    Ok((tools, note))
}

/// The tools `raw` of the pieces (those with sizes of their own) at the copy.
fn moved(
    pieces: &[Piece],
    raw: &[Option<Arc<Body>>],
    feature: FeatureId,
    c: &CopyAt,
) -> Vec<(usize, Body)> {
    let all = pieces.iter().zip(raw).enumerate();
    all.filter_map(|(k, (piece, tool))| {
        let motion = piece.at.then(&c.transform);
        let tool = tool.as_ref()?;
        Some((k, copy_of(tool, feature, c.number, &motion)))
    })
    .collect()
}

/// "#4: the depth must be greater than 0".
fn reason(number: u32, why: Failure) -> Detail {
    let mut words = vec![
        Word::Raw(format!("#{number}")),
        Word::Sep(": "),
        Word::Key(why.key),
    ];
    if let Some(detail) = why.detail {
        words.push(Word::Raw(" (".into()));
        words.extend(detail.0);
        words.push(Word::Raw(")".into()));
    }
    Detail(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::RectPattern;

    fn growth(way: GrowWay, columns: bool) -> Growth {
        Growth {
            feature: FeatureId(1),
            path: "FirstLimit\\Length".into(),
            way,
            columns,
        }
    }

    /// Three by two, the original in the middle of the first row.
    fn stand(number: u32) -> Standing {
        let mut p = RectPattern::new();
        p.first.row = 2;
        p.second.instances = 2;
        standing(&FeatureKind::RectPattern(p), number, 6).unwrap()
    }

    #[test]
    fn copies_know_their_place_from_the_original() {
        let at: Vec<(i64, i64, i64)> = (1..=6)
            .map(|n| stand(n))
            .map(|s| (s.i, s.j, s.all))
            .collect();
        assert_eq!(at[0], (0, 0, 0));
        assert_eq!(at[1], (-1, 0, -1));
        assert_eq!(at[2], (1, 0, 1));
        assert_eq!(at[3..], [(-1, 1, 2), (0, 1, 3), (1, 1, 4)]);
    }

    #[test]
    fn sizes_follow_their_rule() {
        let v = |way, columns, number| {
            value(
                &growth(way, columns),
                &stand(number),
                10.0,
                ParamKind::Length,
            )
            .unwrap()
        };
        assert_eq!(v(GrowWay::By(2.0), false, 3), 12.0);
        assert_eq!(v(GrowWay::By(2.0), true, 6), 12.0);
        assert_eq!(v(GrowWay::Times(2.0), false, 2), 5.0);
        // The third copy and all after the list's end have its last value.
        let list = || GrowWay::List(vec![11.0, 13.0]);
        assert_eq!(v(list(), false, 2), 11.0);
        assert_eq!(v(list(), false, 5), 13.0);
        assert_eq!(v(GrowWay::Formula("v0 + 1 mm * k".into()), false, 6), 14.0);
    }

    #[test]
    fn a_formula_knows_only_its_own_names() {
        let g = growth(GrowWay::Formula("v0 + depth".into()), false);
        let why = value(&g, &stand(2), 10.0, ParamKind::Length).unwrap_err();
        assert_eq!(why.key, "err_pattern_size_formula");
    }
}
