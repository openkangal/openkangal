// SPDX-License-Identifier: AGPL-3.0-or-later
//! Slope, taper and length of a curve (docs/design/drawing-views.md): the
//! symbols of ISO 129-1 and ISO 3040, drawn as lines so that every font and
//! file has them, before the value.

use super::annotation::leader_text;
use super::arrow::ArrowKind;
use super::dimension::{arc_line, Dim};
use super::tolerance::{value_block, DimText};
use super::{perp, unit, Style, TextBlock};
use glam::DVec2;
use kangal_base::unit_system::UnitSystem;
use kangal_kernel::draw2d::Stroke;

/// How a slope or a taper reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SlopeForm {
    /// `1:10`.
    #[default]
    Ratio,
    /// `10 %`.
    Percent,
    /// `5.71°`.
    Angle,
}

/// The symbol drawn before a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Symbol {
    /// A right-angled triangle, falling to the left.
    Slope,
    /// A triangle on its side.
    Taper,
    /// An arc over the value.
    Curve,
}

impl Symbol {
    fn lines(self, h: f64, w: f64) -> Vec<Vec<DVec2>> {
        let p = |x: f64, y: f64| DVec2::new(x, y) * h;
        vec![match self {
            Symbol::Slope => vec![p(0.0, 0.0), p(1.5, 0.0), p(1.5, 0.75), p(0.0, 0.0)],
            Symbol::Taper => vec![p(0.0, 0.1), p(0.0, 0.9), p(1.6, 0.5), p(0.0, 0.1)],
            Symbol::Curve => (0..=8)
                .map(|k| {
                    let t = f64::from(k) / 8.0;
                    DVec2::new(w * t, h * (1.25 + 0.4 * 4.0 * t * (1.0 - t)))
                })
                .collect(),
        }]
    }
}

/// `block` with `symbol` in front of it, or over it for a curve's.
fn marked(symbol: Symbol, block: TextBlock, style: &Style) -> TextBlock {
    let h = style.text_height;
    if symbol == Symbol::Curve {
        let mut out = block;
        out.lines.extend(symbol.lines(h, out.width()));
        return out;
    }
    let mut out = TextBlock {
        lines: symbol.lines(h, 0.0),
        under: block.under.clone(),
        ..TextBlock::default()
    };
    out.append(block, h * 0.4);
    out
}

/// The block of value `rise` over 1 (an angle of `degrees`) in `form`.
fn slope_block(
    rise: f64,
    degrees: f64,
    form: SlopeForm,
    text: &DimText,
    style: &Style,
) -> TextBlock {
    // A ratio has no unit, nor has its tolerance.
    let style = &match style.units {
        UnitSystem::Mm => *style,
        _ => style.written_in(None),
    };
    let mut own = text.clone();
    let digits = |v: f64| {
        let step = text
            .look
            .decimals
            .map_or(style.precision, |d| 10f64.powi(-i32::from(d.min(8))));
        style.number(v, step)
    };
    match form {
        SlopeForm::Angle => return value_block(degrees, true, &own, style),
        _ if own.value.is_some() => {}
        SlopeForm::Percent => own.value = Some(format!("{} %", digits(100.0 * rise))),
        SlopeForm::Ratio if rise < 1e-9 => own.value = Some("0".into()),
        SlopeForm::Ratio if rise > 1.0 => own.value = Some(format!("{}:1", digits(rise))),
        SlopeForm::Ratio => own.value = Some(format!("1:{}", digits(1.0 / rise))),
    }
    value_block(rise, false, &own, style)
}

fn leader_end(dim: &Dim) -> ArrowKind {
    match dim.arrow {
        ArrowKind::Oblique => ArrowKind::Open,
        a => a,
    }
}

/// The rise of the line `a`-`b` over 1 along `reference`, and its angle to
/// it in degrees.
pub fn slope_of(a: DVec2, b: DVec2, reference: DVec2) -> (f64, f64) {
    let r = unit(reference);
    let v = b - a;
    let angle = v.dot(perp(r)).abs().atan2(v.dot(r).abs());
    (angle.tan(), angle.to_degrees())
}

/// The slope of the line `a`-`b` against `reference`, on a leader from its
/// middle.
pub fn slope(
    [a, b]: [DVec2; 2],
    reference: DVec2,
    at: DVec2,
    form: SlopeForm,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let (rise, degrees) = slope_of(a, b, reference);
    let block = slope_block(rise, degrees, form, &dim.text, style);
    let block = marked(Symbol::Slope, block, style);
    leader_text(&[a.midpoint(b), at], &block, leader_end(dim), style)
}

/// The taper of a cone with the outlines `l1` and `l2`: the change of its
/// diameter over a length of 1, and its whole angle in degrees.
pub fn taper_of(l1: [DVec2; 2], l2: [DVec2; 2]) -> (f64, f64) {
    let (d1, d2) = (unit(l1[1] - l1[0]), unit(l2[1] - l2[0]));
    let angle = d1.perp_dot(d2).abs().atan2(d1.dot(d2).abs());
    (2.0 * (angle / 2.0).tan(), angle.to_degrees())
}

/// The taper between two outlines, on a leader from the middle of the first.
pub fn taper(
    l1: [DVec2; 2],
    l2: [DVec2; 2],
    at: DVec2,
    form: SlopeForm,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let (ratio, degrees) = taper_of(l1, l2);
    let block = slope_block(ratio, degrees, form, &dim.text, style);
    let block = marked(Symbol::Taper, block, style);
    leader_text(&[l1[0].midpoint(l1[1]), at], &block, leader_end(dim), style)
}

/// The length of the arc about `center` from `start` over `sweep`: an arc
/// with arrows through `at`, along the one measured.
pub fn arc_length(
    center: DVec2,
    radius: f64,
    [start, sweep]: [f64; 2],
    at: DVec2,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let block = value_block(radius * sweep, false, &dim.text, style);
    let block = marked(Symbol::Curve, block, style);
    let r = at.distance(center).max(1e-6);
    // Off the arc by the gap, on the side the line is on.
    let off = if r < radius { -1.0 } else { 1.0 } * style.extension_gap;
    let ends = [Some(radius + off); 2];
    arc_line(center, [start, sweep], r, ends, &block, dim, style)
}

/// The length of any other curve, on a leader to its point `on`.
pub fn curve_length(length: f64, on: DVec2, at: DVec2, dim: &Dim, style: &Style) -> Vec<Stroke> {
    let block = value_block(length, false, &dim.text, style);
    let block = marked(Symbol::Curve, block, style);
    leader_text(&[on, at], &block, leader_end(dim), style)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::Prim;

    fn said(strokes: &[Stroke]) -> Vec<String> {
        strokes
            .iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_cone_of_one_in_ten() {
        // Ø40 to Ø30 over 100.
        let up = [DVec2::new(0.0, 20.0), DVec2::new(100.0, 15.0)];
        let down = [DVec2::new(100.0, -15.0), DVec2::new(0.0, -20.0)];
        let (c, angle) = taper_of(up, down);
        assert!((c - 0.1).abs() < 1e-12, "{c}");
        assert!((angle - 2.0 * (0.05f64).atan().to_degrees()).abs() < 1e-9);
        let (at, dim, style) = (DVec2::new(60.0, 40.0), Dim::default(), Style::default());
        for (form, want) in [
            (SlopeForm::Ratio, "1:10"),
            (SlopeForm::Percent, "10 %"),
            (SlopeForm::Angle, "5.72°"),
        ] {
            assert_eq!(said(&taper(up, down, at, form, &dim, &style)), [want]);
        }
        // One side alone slopes half of that.
        let s = slope(up, DVec2::X, at, SlopeForm::Ratio, &dim, &style);
        assert_eq!(said(&s), ["1:20"]);
    }

    #[test]
    fn a_quarter_of_an_arc_is_measured_along_it() {
        let quarter = [0.0, std::f64::consts::FRAC_PI_2];
        let at = DVec2::new(20.0, 20.0);
        let s = arc_length(
            DVec2::ZERO,
            20.0,
            quarter,
            at,
            &Dim::default(),
            &Style::default(),
        );
        assert_eq!(said(&s), ["31.42"]);
        assert!(s.iter().any(|s| matches!(s.prim, Prim::Arc { radius, .. }
            if (radius - at.length()).abs() < 1e-9)));
    }
}
