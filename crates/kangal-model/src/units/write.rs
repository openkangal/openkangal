// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers as text (docs/design/parameters.md §6): decimals, trailing
//! zeros, the decimal sign, powers of ten, fractions of an inch, feet with
//! inches, degrees with minutes and seconds. Whatever is written here is
//! read back by the formula language to the same value within the accuracy
//! shown.

use crate::command::number_text;

/// How numbers are written, beside their units and decimals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// `2.500` instead of `2.5`.
    pub trailing_zeros: bool,
    /// `2,5` instead of `2.5`.
    pub comma: bool,
    /// The finest fraction of an inch (16: sixteenths); 0: decimals.
    pub fraction: u16,
    /// Write values with a power of ten from `10^large` on and below
    /// `10^-small`; 0: never.
    pub large: u8,
    pub small: u8,
}

impl Style {
    /// Is a comma written now? Never for a program (`reader.rs`).
    pub fn has_comma(self) -> bool {
        self.comma && !super::reader::is_program()
    }

    /// The text with the decimal sign of the style.
    pub(super) fn signed(self, text: String) -> String {
        if self.has_comma() {
            text.replace('.', ",")
        } else {
            text
        }
    }

    /// `v` with `decimals`.
    pub(super) fn plain(self, v: f64, decimals: usize) -> String {
        let a = v.abs();
        let big = self.large > 0 && a >= 10f64.powi(i32::from(self.large));
        let tiny = self.small > 0 && a > 0.0 && a < 10f64.powi(-i32::from(self.small));
        if big || tiny {
            let text = format!("{v:.decimals$e}");
            let (mantissa, power) = text.split_once('e').unwrap_or((&text, "0"));
            let mantissa = match self.trailing_zeros || !mantissa.contains('.') {
                true => mantissa,
                false => mantissa.trim_end_matches('0').trim_end_matches('.'),
            };
            return format!("{mantissa}e{power}");
        }
        let text = number_text(v, decimals);
        if self.trailing_zeros && decimals > 0 {
            // The rounding of `number_text`, its zeros put back.
            let shown = text.split_once('.').map_or(0, |(_, d)| d.len());
            let dot = if shown == 0 { "." } else { "" };
            return format!("{text}{dot}{}", "0".repeat(decimals - shown));
        }
        text
    }

    /// Inches as `3 1/2`, or with decimals.
    pub(super) fn inches(self, v: f64, decimals: usize) -> String {
        if self.fraction == 0 {
            return self.plain(v, decimals);
        }
        let of = f64::from(self.fraction);
        let ticks = (v.abs() * of).round();
        let sign = if v < 0.0 && ticks > 0.0 { "-" } else { "" };
        format!("{sign}{}", mixed(ticks, of))
    }

    /// Inches as feet and inches: `1' 3 1/2"`.
    pub(super) fn feet_inches(self, v: f64, decimals: usize) -> String {
        // In the smallest step shown, so that 11.999 inches are a foot and
        // never twelve inches.
        let step = match self.fraction {
            0 => 10f64.powi(decimals as i32),
            n => f64::from(n),
        };
        let ticks = (v.abs() * step).round();
        let feet = (ticks / (12.0 * step)).floor();
        let rest = ticks - feet * 12.0 * step;
        let inches = match self.fraction {
            0 => self.plain(rest / step, decimals),
            _ => mixed(rest, step),
        };
        let sign = if v < 0.0 && ticks > 0.0 { "-" } else { "" };
        if feet > 0.0 {
            format!("{sign}{feet}' {inches}\"")
        } else {
            format!("{sign}{inches}\"")
        }
    }

    /// Degrees as degrees, minutes and seconds: `30° 15' 20"`. A second is
    /// about the fourth decimal of a degree.
    pub(super) fn minutes(self, v: f64, decimals: usize) -> String {
        let decimals = decimals.saturating_sub(3);
        let step = 10f64.powi(decimals as i32);
        let ticks = (v.abs() * 3600.0 * step).round();
        let degrees = (ticks / (3600.0 * step)).floor();
        let rest = ticks - degrees * 3600.0 * step;
        let minutes = (rest / (60.0 * step)).floor();
        let seconds = (rest - minutes * 60.0 * step) / step;
        let mut text = String::new();
        if v < 0.0 && ticks > 0.0 {
            text.push('-');
        }
        text.push_str(&format!("{degrees}\u{b0}"));
        if minutes > 0.0 || seconds > 0.0 {
            text.push_str(&format!(" {minutes}'"));
        }
        if seconds > 0.0 {
            text.push_str(&format!(" {}\"", number_text(seconds, decimals)));
        }
        text
    }
}

/// `ticks` of `1/of` as a mixed number in lowest terms: `3 1/2`, `3/4`, `2`.
fn mixed(ticks: f64, of: f64) -> String {
    let whole = (ticks / of).floor();
    let (mut n, mut d) = (ticks - whole * of, of);
    if n == 0.0 {
        return format!("{whole}");
    }
    while n % 2.0 == 0.0 && d % 2.0 == 0.0 {
        n /= 2.0;
        d /= 2.0;
    }
    if whole > 0.0 {
        format!("{whole} {n}/{d}")
    } else {
        format!("{n}/{d}")
    }
}
