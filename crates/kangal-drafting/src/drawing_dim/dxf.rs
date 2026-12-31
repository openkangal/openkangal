// SPDX-License-Identifier: AGPL-3.0-or-later
//! A dimension of a view as DXF keeps one (docs/design/hand-over.md,
//! "Dimensions in DXF"): lengths, radii and diameters. What DXF has no
//! dimension for, or would write otherwise than we do, stays strokes.

use super::{
    dimension_strokes, DimKind, Dimension, Measure, StoredTolerance, Style, PICK_TOLERANCE,
};
use crate::drafting_symbols::tolerance::prefix_with_sign;
use crate::drawing::View;
use crate::drawing_dim_look::{StoredFrame, MAX_DECIMALS};
use glam::DVec2;
use kangal_base::unit_system::UnitSystem;
use kangal_exchange::export::dxf::dims::{Dim, Look, Points};
use kangal_exchange::export::sheet2d::text_box;
use kangal_kernel::draw2d::Prim;

/// The text with `<>` for the measured value.
fn text(d: &Dimension, words: Style) -> String {
    let sign = match d.kind {
        DimKind::Radius => "R",
        DimKind::Diameter => "Ø",
        _ => "",
    };
    let before = match sign {
        "" => d.counted_prefix(),
        sign => prefix_with_sign(&d.counted_prefix(), sign),
    };
    let mut out = match (&d.value, before.strip_suffix(sign)) {
        (Some(typed), _) => format!("{before}{typed}{}", d.suffix),
        // The reader puts the sign of the kind before its number.
        (None, Some(count)) => format!("{count}<>{}", d.suffix),
        // A sign of its own ("M10"): the whole as it is written.
        (None, None) => d.label_with(words),
    };
    if let StoredTolerance::Class { class, .. } = &d.tolerance {
        out = format!("{out} {class}");
    }
    if !d.below.is_empty() {
        out = format!("{out}\\X{}", d.below);
    }
    out
}

/// Dimension `d` of view `v` on the paper; `None`: it stays strokes.
pub fn as_dxf(v: &View, d: &Dimension) -> Option<Dim> {
    let look = &d.look;
    let words = v.words();
    let one_unit = look.inches.is_none() && (words.second.is_none() || look.one_unit);
    let as_usual = !look.half && look.lines_as_usual() && d.above.is_empty();
    let own_points = d.refs.iter().any(|r| r.crossing.is_some());
    let plain = !d.lost
        && !d.is_apart(&v.cache)
        && one_unit
        && as_usual
        && !own_points
        && look.frame == StoredFrame::None;
    // A view shortened by breaks measures something else than it shows.
    if !plain || !v.fold().is_flat() || v.units == Some(UnitSystem::FootInch) {
        return None;
    }
    let tolerance = match &d.tolerance {
        StoredTolerance::None | StoredTolerance::Class { values: false, .. } => None,
        StoredTolerance::Symmetric(t) => Some([*t, -*t]),
        StoredTolerance::Deviations { upper, lower } => Some([*upper, *lower]),
        StoredTolerance::Limits { .. } | StoredTolerance::Class { values: true, .. } => {
            return None
        }
    };
    let units = v.units.unwrap_or(UnitSystem::Mm);
    if tolerance.is_some() && units != UnitSystem::Mm {
        return None;
    }
    let near = PICK_TOLERANCE / v.scale.max(1e-9);
    let at = d.at();
    let place = |p: DVec2| v.to_sheet(p);
    let points = match d.measure()? {
        Measure::Linear(from, to, o) => {
            // Drawn half to a point that is not shown.
            if !v.shows(from, near) || !v.shows(to, near) {
                return None;
            }
            let along = o.direction(from, to).try_normalize()?;
            let across = along.perp();
            let line = place(to + across * (at - to).dot(across));
            let (from, to) = (place(from), place(to));
            let level = along.x.abs() < 1e-9 || along.y.abs() < 1e-9;
            match !level && (to - from).perp_dot(along).abs() < 1e-9 * from.distance(to) {
                true => Points::Along { line, from, to },
                false => Points::Turned {
                    line,
                    from,
                    to,
                    angle: along.to_angle(),
                },
            }
        }
        Measure::Diameter(c, r) => {
            let out = (at - c).normalize_or(DVec2::X) * r;
            if !v.shows(c + out, near) || !v.shows(c - out, near) {
                return None;
            }
            Points::Diameter {
                from: place(c - out),
                to: place(c + out),
            }
        }
        Measure::Radius(c, r) => Points::Radius {
            centre: place(c),
            on: place(c + (at - c).normalize_or(DVec2::X) * r),
        },
        _ => return None,
    };
    let strokes = dimension_strokes(v, d);
    let text_at = strokes.iter().find_map(|s| match &s.prim {
        Prim::Text {
            at,
            height,
            angle,
            anchor,
            text,
        } => {
            let corners = text_box(*at, *height, *angle, *anchor, text);
            Some((corners[0] + corners[2]) / 2.0)
        }
        _ => None,
    })?;
    let usual = match units {
        UnitSystem::Mm => 2,
        UnitSystem::M => 4,
        _ => 3,
    };
    let decimals = |style: Option<u8>| style.map_or(usual, |d| d.min(MAX_DECIMALS));
    Some(Dim {
        points,
        look: Look {
            factor: 1.0 / (v.scale * units.length()),
            decimals: decimals(look.decimals.or(v.house.decimals)),
            keep_zeros: look.keep_zeros || v.house.keep_zeros,
            tolerance,
            text_height: words.text_height,
            arrow: words.arrow_length,
        },
        text: text(d, words),
        text_at,
        text_moved: d.text_shift.is_some(),
        strokes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dimension(kind: DimKind) -> Dimension {
        Dimension::new(1, kind, Vec::new(), DVec2::ZERO)
    }

    #[test]
    fn the_text_leaves_the_number_and_the_sign_to_the_reader() {
        let mut d = dimension(DimKind::Diameter);
        assert_eq!(text(&d, Style::default()), "<>");
        d.prefix = "6x ".into();
        assert_eq!(text(&d, Style::default()), "6x <>");
        d.tolerance = StoredTolerance::Class {
            class: "H7".into(),
            values: false,
        };
        assert_eq!(text(&d, Style::default()), "6x <> H7");
        d.value = Some("12".into());
        assert_eq!(text(&d, Style::default()), "6x Ø12 H7");
        let mut length = dimension(DimKind::Linear {
            orientation: Default::default(),
        });
        length.prefix = "Ø".into();
        length.suffix = " max".into();
        length.below = "ground".into();
        assert_eq!(text(&length, Style::default()), "Ø<> max\\Xground");
    }
}
