// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimension values and their tolerances as text blocks (ISO 129-1,
//! ISO 14405-1): plus-minus, deviations, limits and ISO 286 classes.

use super::{iso286, Style, TextBlock};
use glam::DVec2;
use kangal_base::unit_system::UnitSystem;

/// The tolerance written with a dimension value.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Tolerance {
    #[default]
    None,
    /// "25 ±0.1".
    Symmetric(f64),
    /// Upper and lower deviations stacked after the value: "25 +0.2 / -0.1".
    Deviations { upper: f64, lower: f64 },
    /// The two limits stacked in place of the value: "25.2 / 24.9".
    Limits { upper: f64, lower: f64 },
    /// An ISO 286 class or fit: "25 H7" or "25 H7/g6". With `values`, the
    /// deviations of the (first) class follow in brackets, looked up for the
    /// nominal value.
    Class { class: String, values: bool },
}

/// What a value is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ValueFrame {
    #[default]
    None,
    /// Boxed: a theoretically exact dimension (ISO 1101).
    Exact,
    /// In parentheses: a reference dimension (ISO 129-1).
    Reference,
}

/// How a value is written beyond its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ValueLook {
    /// Decimals of the value; `None`: the style's rounding.
    pub decimals: Option<u8>,
    /// Trailing zeros are written ("25.00").
    pub keep_zeros: bool,
    /// A length is also written in inches, in brackets after the value,
    /// with this many decimals; in millimetres where the drawing itself is
    /// in inches.
    pub inches: Option<u8>,
    /// Not in the second unit of the style.
    pub one_unit: bool,
    pub frame: ValueFrame,
}

/// What is written on a dimension: an optional prefix ("Ø", "R", "M"),
/// the value, a suffix ("°", " deep") and the tolerance. `value: None`
/// writes the measured value.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DimText {
    pub prefix: String,
    /// Replaces the measured value when set (a fake dimension).
    pub value: Option<String>,
    pub suffix: String,
    /// Written under the dimension line.
    pub below: String,
    /// Written over the value.
    pub above: String,
    pub tolerance: Tolerance,
    /// Decimals, second unit and frame.
    pub look: ValueLook,
}

impl DimText {
    pub fn with_tolerance(tolerance: Tolerance) -> DimText {
        DimText {
            tolerance,
            ..DimText::default()
        }
    }
}

/// What is written before a value whose kind has the sign `sign` ("Ø", "R"):
/// the sign alone, or after a prefix that only counts ("6x "). Any other
/// prefix ("M", "2x Ø") stands as it is.
pub fn prefix_with_sign(prefix: &str, sign: &str) -> String {
    let count = prefix.trim_end().trim_end_matches(['x', 'X', '×']);
    let counts = count.len() < prefix.trim_end().len()
        && !count.trim().is_empty()
        && count.trim().chars().all(|c| c.is_ascii_digit());
    if prefix.is_empty() {
        sign.to_owned()
    } else if counts {
        format!("{} {sign}", prefix.trim_end())
    } else {
        prefix.to_owned()
    }
}

/// A deviation written with its sign; zero is written bare "0".
pub fn signed(style: &Style, step: f64, v: f64) -> String {
    let s = style.number(v, step);
    if !s.contains(|c: char| ('1'..='9').contains(&c)) {
        "0".into()
    } else if v > 0.0 {
        format!("+{s}")
    } else {
        s
    }
}

/// Two small texts, upper over lower, starting at the same x, the lower one
/// on the main baseline. Their texts are padded to the same start.
fn stacked(upper: &str, lower: &str, style: &Style) -> TextBlock {
    let h = style.small_height();
    let gap = h * 0.5;
    TextBlock {
        runs: vec![
            (DVec2::new(0.0, h + gap), h, upper.to_string()),
            (DVec2::ZERO, h, lower.to_string()),
        ],
        ..Default::default()
    }
}

/// The text block of a dimension with measured value `measured` (a length
/// in millimetres, or degrees for angles when `angle` is set). The block's
/// origin is the start of the main baseline.
pub fn value_block(measured: f64, angle: bool, text: &DimText, style: &Style) -> TextBlock {
    let look = &text.look;
    let step = |decimals: u8| 10f64.powi(-i32::from(decimals.min(8)));
    let mut own = *style;
    own.keep_zeros |= look.keep_zeros;
    if let Some(d) = look.decimals {
        own.precision = step(d);
        own.angle_precision = step(d);
    }
    // A tolerance keeps the digits it was given, however coarse the value.
    let tol = |s: &Style| if angle { s.angle_precision } else { s.precision } / 10.0;
    let fine = tol(&own).min(tol(style));
    let mut block = match (angle, style.units) {
        (true, _) | (_, UnitSystem::Mm) => plain_block(measured, angle, text, &own, fine),
        (_, units) => {
            let text = DimText {
                tolerance: in_units(&text.tolerance, units),
                ..text.clone()
            };
            plain_block(measured / units.length(), false, &text, &own, fine)
        }
    };
    let inches = look.inches.or(style.second.filter(|_| !look.one_unit));
    if let (Some(d), false, None) = (inches, angle, &text.value) {
        let units = match style.units {
            UnitSystem::Inch | UnitSystem::FootInch => UnitSystem::Mm,
            _ => UnitSystem::Inch,
        };
        // A class says the same in every unit: it is written once.
        let (d, tolerance) = within(&text.tolerance, measured, units, d);
        let other = Style {
            precision: step(d),
            units,
            ..own
        };
        let second = DimText {
            tolerance,
            ..DimText::default()
        };
        let gap = style.text_height * 0.3;
        block.append(TextBlock::single("[", style.text_height), gap);
        block.append(
            plain_block(
                measured / units.length(),
                false,
                &second,
                &other,
                tol(&other),
            ),
            0.0,
        );
        block.append(TextBlock::single("]", style.text_height), 0.0);
    }
    let mut block = match look.frame {
        ValueFrame::None => block,
        ValueFrame::Exact => block.boxed(style.text_gap.max(style.text_height * 0.25)),
        ValueFrame::Reference => {
            let mut b = TextBlock::single("(", style.text_height);
            b.append(block, 0.0);
            b.append(TextBlock::single(")", style.text_height), 0.0);
            b
        }
    };
    if !text.above.is_empty() {
        let y = block.bounds().1.y + style.text_offset;
        let over = (DVec2::new(0.0, y), style.text_height, text.above.clone());
        block.runs.push(over);
    }
    if !text.below.is_empty() {
        let (h, foot) = (style.text_height, block.bounds().0.y);
        let y = foot - 2.0 * style.text_offset - h;
        block.under = Some((y, h, text.below.clone()));
    }
    block
}

/// The tolerance of `measured` mm in a second unit, with the decimals it needs,
/// `decimals` at least: its limits are rounded inwards, so that what is right
/// in the second unit is right in the first.
fn within(t: &Tolerance, measured: f64, units: UnitSystem, decimals: u8) -> (u8, Tolerance) {
    let (upper, lower) = match t {
        Tolerance::None | Tolerance::Class { .. } => return (decimals, Tolerance::None),
        Tolerance::Symmetric(v) => (v.abs(), -v.abs()),
        Tolerance::Deviations { upper, lower } | Tolerance::Limits { upper, lower } => {
            (*upper, *lower)
        }
    };
    let k = units.length();
    for d in decimals.min(8)..=8 {
        let n = 10f64.powi(i32::from(d));
        let whole = |v: f64| v / k * n;
        // What is a whole number but for the last bits is one.
        let up = (whole(measured + upper) + 1e-6).floor();
        let low = (whole(measured + lower) - 1e-6).ceil();
        if low > up {
            continue;
        }
        let nominal = whole(measured).round();
        let (upper, lower) = ((up - nominal) / n, (low - nominal) / n);
        let t = match t {
            Tolerance::Limits { .. } => Tolerance::Limits {
                // Taken from the size as it is, so that they come out round.
                upper: up / n - measured / k,
                lower: low / n - measured / k,
            },
            _ => Tolerance::Deviations { upper, lower },
        };
        return (d, t);
    }
    (decimals, in_units(t, units))
}

/// A tolerance of millimetres in `units`.
fn in_units(t: &Tolerance, units: UnitSystem) -> Tolerance {
    let k = units.length();
    match t {
        Tolerance::None => Tolerance::None,
        Tolerance::Symmetric(v) => Tolerance::Symmetric(v / k),
        Tolerance::Deviations { upper, lower } => Tolerance::Deviations {
            upper: upper / k,
            lower: lower / k,
        },
        Tolerance::Limits { upper, lower } => Tolerance::Limits {
            upper: upper / k,
            lower: lower / k,
        },
        // Read off for the size in mm where it is written.
        Tolerance::Class { .. } => t.clone(),
    }
}

fn plain_block(measured: f64, angle: bool, text: &DimText, style: &Style, fine: f64) -> TextBlock {
    let h = style.text_height;
    let step = if angle {
        style.angle_precision
    } else {
        style.precision
    };
    // A length is in the units of the style by now.
    let write = |v: f64, step: f64| match angle {
        true => style.number(v, step),
        false => style.in_unit(v, step),
    };
    let nominal = text.value.clone().unwrap_or_else(|| write(measured, step));
    let unit = if angle && text.value.is_none() {
        "°"
    } else {
        ""
    };
    let main = format!("{}{nominal}{unit}{}", text.prefix, text.suffix);
    let gap = h * 0.3;
    match &text.tolerance {
        Tolerance::None => TextBlock::single(&main, h),
        Tolerance::Symmetric(t) => {
            let tol = format!("±{}", style.number(t.abs(), fine));
            let mut b = TextBlock::single(&main, h);
            b.append(TextBlock::single(&tol, h), gap);
            b
        }
        Tolerance::Deviations { upper, lower } => {
            let mut b = TextBlock::single(&main, h);
            if (upper + lower).abs() < 1e-12 && upper.abs() > 0.0 {
                // Equal deviations read better as plus-minus.
                b.append(
                    TextBlock::single(&format!("±{}", style.number(upper.abs(), fine)), h),
                    gap,
                );
            } else {
                b.append(
                    stacked(
                        &signed(style, fine, *upper),
                        &signed(style, fine, *lower),
                        style,
                    ),
                    gap,
                );
            }
            b
        }
        Tolerance::Limits { upper, lower } => {
            let hi = format!("{}{}{unit}", text.prefix, write(measured + upper, fine));
            let lo = format!("{}{}{unit}", text.prefix, write(measured + lower, fine));
            let lh = h * 0.85;
            TextBlock {
                runs: vec![(DVec2::new(0.0, lh * 1.5), lh, hi), (DVec2::ZERO, lh, lo)],
                ..Default::default()
            }
        }
        Tolerance::Class { class, values } => {
            let mut b = TextBlock::single(&main, h);
            b.append(TextBlock::single(class, h), gap);
            if *values {
                let first = class.split('/').next().unwrap_or(class);
                // The table is of millimetres.
                let k = if angle { 1.0 } else { style.units.length() };
                let read = iso286::deviations(first, measured * k);
                if let Ok((up, lo)) = read.map(|(up, lo)| (up / k, lo / k)) {
                    let mut dev = TextBlock::single("(", h);
                    dev.append(
                        stacked(&signed(style, fine, up), &signed(style, fine, lo), style),
                        gap * 0.5,
                    );
                    dev.append(TextBlock::single(")", h), gap * 0.5);
                    b.append(dev, gap);
                }
            }
            b
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(b: &TextBlock) -> Vec<&str> {
        b.runs.iter().map(|r| r.2.as_str()).collect()
    }

    #[test]
    fn plain_and_symmetric() {
        let s = Style::default();
        let b = value_block(25.0, false, &DimText::default(), &s);
        assert_eq!(texts(&b), ["25"]);
        let b = value_block(
            25.0,
            false,
            &DimText::with_tolerance(Tolerance::Symmetric(0.1)),
            &s,
        );
        assert_eq!(texts(&b), ["25", "±0.1"]);
    }

    #[test]
    fn deviations_stack_upper_over_lower() {
        let s = Style::default();
        let t = Tolerance::Deviations {
            upper: 0.2,
            lower: 0.0,
        };
        let b = value_block(40.0, false, &DimText::with_tolerance(t), &s);
        assert_eq!(texts(&b), ["40", "+0.2", "0"]);
        assert!(b.runs[1].0.y > b.runs[2].0.y);
        assert_eq!(b.runs[1].0.x, b.runs[2].0.x);
    }

    #[test]
    fn limits_replace_the_value() {
        let s = Style::default();
        let t = Tolerance::Limits {
            upper: 0.1,
            lower: -0.05,
        };
        let b = value_block(20.0, false, &DimText::with_tolerance(t), &s);
        assert_eq!(texts(&b), ["20.1", "19.95"]);
    }

    #[test]
    fn class_with_values_looks_up_iso_286() {
        let s = Style::default();
        let t = Tolerance::Class {
            class: "H7".into(),
            values: true,
        };
        let mut text = DimText::with_tolerance(t);
        text.prefix = "Ø".into();
        let b = value_block(25.0, false, &text, &s);
        assert_eq!(texts(&b), ["Ø25", "H7", "(", "+0.021", "0", ")"]);
    }

    #[test]
    fn a_prefix_that_counts_keeps_the_sign_of_the_kind() {
        for (prefix, whole) in [
            ("", "Ø"),
            ("6x ", "6x Ø"),
            ("6x", "6x Ø"),
            ("12 × ", "12 × Ø"),
            ("2x Ø", "2x Ø"),
            ("M", "M"),
            ("x", "x"),
        ] {
            assert_eq!(prefix_with_sign(prefix, "Ø"), whole, "{prefix:?}");
        }
    }

    #[test]
    fn decimals_second_unit_and_frames() {
        let s = Style::default();
        let mut text = DimText::with_tolerance(Tolerance::Symmetric(0.127));
        text.look = ValueLook {
            decimals: Some(1),
            keep_zeros: true,
            inches: Some(3),
            one_unit: false,
            frame: ValueFrame::None,
        };
        let b = value_block(50.8, false, &text, &s);
        assert_eq!(texts(&b), ["50.8", "±0.127", "[", "2.000", "±0.0050", "]"]);
        // Runs follow each other without overlap.
        assert!(b.runs.windows(2).all(|w| w[0].0.x < w[1].0.x));
        text = DimText::default();
        text.look.frame = ValueFrame::Reference;
        assert_eq!(
            texts(&value_block(25.0, false, &text, &s)),
            ["(", "25", ")"]
        );
        text.look.frame = ValueFrame::Exact;
        let b = value_block(25.0, false, &text, &s);
        assert_eq!((b.runs.len(), b.boxes.len()), (1, 1));
        assert_eq!(b.place(DVec2::ZERO, DVec2::ZERO, 0.0, s.thin).len(), 2);
    }

    /// 25.4 +-0.1 is 1 inch from 0.9961 to 1.0039: 0.99606 and 1.00394 rounded
    /// inwards.
    #[test]
    fn a_second_unit_never_widens_the_limits() {
        let s = Style::default();
        let mut text = DimText::with_tolerance(Tolerance::Symmetric(0.1));
        text.look.inches = Some(4);
        let b = value_block(25.4, false, &text, &s);
        assert_eq!(texts(&b), ["25.4", "±0.1", "[", "1", "±0.0039", "]"]);
        text.tolerance = Tolerance::Limits {
            upper: 0.1,
            lower: -0.1,
        };
        let b = value_block(25.4, false, &text, &s);
        assert_eq!(texts(&b)[3..5], ["1.0039", "0.9961"]);
        // Four decimals are the first that say it.
        text.tolerance = Tolerance::Deviations {
            upper: 0.004,
            lower: 0.001,
        };
        text.look.inches = Some(2);
        let b = value_block(25.4, false, &text, &s);
        assert_eq!(texts(&b)[4..7], ["1", "+0.0001", "+0.0001"]);
        // The drawing asks for inches, this dimension not.
        let house = Style {
            second: Some(3),
            ..s
        };
        let mut text = DimText::default();
        assert_eq!(value_block(25.4, false, &text, &house).runs.len(), 4);
        text.look.one_unit = true;
        assert_eq!(value_block(25.4, false, &text, &house).runs.len(), 1);
    }

    #[test]
    fn angles_get_a_degree_sign() {
        let s = Style::default();
        let b = value_block(45.0, true, &DimText::default(), &s);
        assert_eq!(texts(&b), ["45°"]);
    }
}
