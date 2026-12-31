// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions of a view put in line with each other or at even steps
//! or all in rows round it (docs/design/product-drawing-options.md, Line Up), and a place clear of
//! the others for a new one.

use crate::drawing::{ItemId, View};
use crate::drawing_dim::{dimension_strokes, nearest, Dimension, Spacing};
use crate::drawing_generate::{Ground, Layout};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_box;
use kangal_kernel::draw2d::Prim;

/// The most rows a new dimension is moved out by to find a clear place.
const MOST_ROWS: usize = 30;

/// Two dimension lines are parallel when the sine between them is below
/// this.
const PARALLEL: f64 = 1e-6;

/// Can `other` be lined up with `first`: both lengths, the same way?
pub fn fits(first: &Dimension, other: &Dimension) -> Result<(), &'static str> {
    let (d, _) = first.line_direction().ok_or("err_drw_lineup_kind")?;
    let (e, _) = other.line_direction().ok_or("err_drw_lineup_kind")?;
    if d.perp_dot(e).abs() > PARALLEL {
        return Err("err_drw_lineup_direction");
    }
    Ok(())
}

/// Where the `k`-th dimension after `first` goes when each line is `step`
/// (view plane) farther out than the one before; 0 puts it on the line of
/// `first`. Its text keeps its place along the line.
pub fn place(first: &Dimension, other: &Dimension, k: usize, step: f64) -> Option<DVec2> {
    let (d, from) = first.line_direction()?;
    let n = DVec2::new(-d.y, d.x);
    let height = (first.at() - from).dot(n);
    let out = if height < 0.0 { -1.0 } else { 1.0 };
    let line = first.at() + n * (out * step * k as f64);
    let at = other.at();
    Some(at + n * (line - at).dot(n))
}

/// The boxes of the texts of `dim` on the sheet.
fn texts(v: &View, dim: &Dimension) -> Vec<[DVec2; 4]> {
    (dimension_strokes(v, dim).iter())
        .filter_map(|s| match &s.prim {
            Prim::Text {
                at,
                height,
                angle,
                anchor,
                text,
            } => Some(text_box(*at, *height, *angle, *anchor, text)),
            _ => None,
        })
        .collect()
}

/// Do two boxes share more than their border? Two convex outlines are apart
/// when one of their sides divides them.
fn overlap(a: &[DVec2; 4], b: &[DVec2; 4]) -> bool {
    let divided = |a: &[DVec2; 4], b: &[DVec2; 4]| {
        (0..4).any(|k| {
            let n = (a[(k + 1) % 4] - a[k]).perp();
            let along = |c: &[DVec2; 4]| {
                let t = c.map(|p| p.dot(n));
                let lo = t.iter().copied().fold(f64::INFINITY, f64::min);
                (lo, t.iter().copied().fold(f64::NEG_INFINITY, f64::max))
            };
            let ((lo, hi), (from, to)) = (along(a), along(b));
            hi <= from || to <= lo
        })
    };
    !divided(a, b) && !divided(b, a)
}

/// Do the texts of `a` and `b` lie over each other?
pub fn texts_overlap(v: &View, a: &Dimension, b: &Dimension) -> bool {
    let of_b = texts(v, b);
    (texts(v, a).iter()).any(|t| of_b.iter().any(|o| overlap(t, o)))
}

/// The lengths of a view put in rows round it.
#[derive(Clone, Debug, Default)]
pub struct Tidied {
    /// Those with a new place.
    pub moved: Vec<Dimension>,
    /// Those there is no room for: they stay where they are.
    pub left: Vec<ItemId>,
}

/// The lengths of `v` (only those of `only`, when it names some) in rows round
/// the view, the short ones inside, as generated dimensions are put; clear of
/// the dimensions that stay and of `ground`. Their values and texts stay, a
/// text moved by hand goes back to its middle.
pub fn tidy(v: &View, only: &[ItemId], spacing: Spacing, ground: &mut Ground) -> Tidied {
    let wanted =
        |d: &Dimension| d.linear_frame().is_some() && (only.is_empty() || only.contains(&d.id));
    let mut lengths: Vec<&Dimension> = v.dimensions.iter().filter(|d| wanted(d)).collect();
    let long = |d: &Dimension| d.measured().unwrap_or(0.0);
    lengths.sort_by(|a, b| long(a).total_cmp(&long(b)));
    let mut bare = v.clone();
    bare.dimensions.retain(|d| !wanted(d));
    let mut out = Tidied::default();
    // One without room stays: what comes after it keeps clear of it.
    loop {
        let mut stay = bare.clone();
        let kept = v.dimensions.iter().filter(|d| out.left.contains(&d.id));
        stay.dimensions.extend(kept.cloned());
        let Some(mut layout) = Layout::of(&stay, spacing) else {
            return out;
        };
        let mut there = ground.clone();
        out.moved.clear();
        let before = out.left.len();
        for d in lengths.iter().filter(|d| !out.left.contains(&d.id)) {
            let mut new = (*d).clone();
            new.text_shift = None;
            if !layout.place(&mut there, &mut new) {
                out.left.push(d.id);
                break;
            }
            let same = new.text_shift == d.text_shift && new.at().distance(d.at()) < 1e-9;
            if !same {
                out.moved.push(new);
            }
        }
        if out.left.len() == before {
            *ground = there;
            return out;
        }
    }
}

/// The way out of what `dim` measures: across a length, else from the
/// nearest point of what it refers to.
fn outwards(dim: &Dimension) -> DVec2 {
    let at = dim.at();
    let out = match dim.line_direction() {
        Some((d, from)) => {
            let n = d.perp();
            n * (at - from).dot(n)
        }
        None => {
            let on = dim.refs.iter().map(|r| nearest(&r.last, at));
            let on = on.min_by(|a, b| a.0.total_cmp(&b.0));
            on.map_or(DVec2::Y, |(_, p)| at - p)
        }
    };
    out.try_normalize().unwrap_or(DVec2::Y)
}

/// Where `dim`, new in `v` and placed by nobody, goes: its own place, or as
/// many rows farther out as its text needs to lie clear of the others'.
pub fn clear_place(v: &View, dim: &Dimension, spacing: &Spacing) -> DVec2 {
    let step = outwards(dim) * (spacing.between / v.scale.max(1e-9));
    let taken: Vec<_> = v.dimensions.iter().flat_map(|d| texts(v, d)).collect();
    (0..MOST_ROWS)
        .map(|k| dim.at() + step * k as f64)
        .find(|at| {
            let mut moved = dim.clone();
            moved.at = at.to_array();
            !(texts(v, &moved).iter()).any(|t| taken.iter().any(|o| overlap(t, o)))
        })
        .unwrap_or(dim.at())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::CachedPrim;
    use crate::drawing_dim::{DimKind, DimOrientation, GeomRef};

    fn across(id: u64, a: DVec2, b: DVec2, at: DVec2) -> Dimension {
        let orientation = DimOrientation::Horizontal;
        let refs = vec![GeomRef {
            edge: [0, id as usize],
            point: None,
            last: CachedPrim::Line {
                a: a.to_array(),
                b: b.to_array(),
            },
            among: None,
            crossing: None,
        }];
        Dimension::new(id, DimKind::Linear { orientation }, refs, at)
    }

    #[test]
    fn boxes_overlap_or_only_touch() {
        let turned = |at: DVec2, by: f64| {
            let c = [(-5.0, -2.0), (5.0, -2.0), (5.0, 2.0), (-5.0, 2.0)];
            c.map(|(x, y)| at + DVec2::from_angle(by).rotate(DVec2::new(x, y)))
        };
        let here = turned(DVec2::ZERO, 0.0);
        assert!(overlap(&here, &turned(DVec2::new(3.0, 3.0), 0.0)));
        assert!(!overlap(&here, &turned(DVec2::new(3.0, 4.0), 0.0)));
        // Upright beside it: 5 + 2 apart they touch.
        let half = std::f64::consts::FRAC_PI_2;
        assert!(overlap(&here, &turned(DVec2::new(6.9, 0.0), half)));
        assert!(!overlap(&here, &turned(DVec2::new(7.1, 0.0), half)));
        // Aslant past a corner: their upright boxes overlap, they do not.
        let quarter = std::f64::consts::FRAC_PI_4;
        assert!(!overlap(&here, &turned(DVec2::new(6.0, -4.5), quarter)));
    }

    /// The lengths under a stepped shaft.
    #[test]
    fn lengths_under_a_shaft_come_in_line_and_then_in_steps() {
        let v = DVec2::new;
        let first = across(1, v(0.0, 0.0), v(30.0, 0.0), v(15.0, -20.0));
        let second = across(2, v(30.0, -4.0), v(80.0, 0.0), v(50.0, -31.0));
        assert_eq!(fits(&first, &second), Ok(()));
        let in_line = place(&first, &second, 1, 0.0).unwrap();
        assert!((in_line - v(50.0, -20.0)).length() < 1e-12);
        // Farther out: below, since the first is below what it measures.
        let next = place(&first, &second, 2, 7.0).unwrap();
        assert!((next - v(50.0, -34.0)).length() < 1e-12);
    }
}
