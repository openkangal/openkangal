// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values of the open window for the system clipboard (docs/design/
//! small-helps.md, "Copy a value"): one as it is shown, one with every digit,
//! or all of them as rows of name, value and unit.

use super::Session;
use crate::command::FieldValue;
use crate::i18n::tr;

/// `v` with as many digits as it takes to read the same number again, a point
/// for the decimals and no sign between thousands.
fn exact(v: f64) -> String {
    format!("{v:?}").trim_end_matches(".0").to_owned()
}

/// `~12.5 mm` as `12.5` and `mm`.
fn parted(text: &str) -> (&str, &str) {
    let text = text.trim_start_matches('~');
    match text.rsplit_once(' ') {
        Some((value, unit)) if !unit.contains(|c: char| c.is_ascii_digit()) => (value, unit),
        _ => (text, ""),
    }
}

impl Session {
    fn is_value(value: &FieldValue) -> bool {
        matches!(
            value,
            FieldValue::Reading { .. } | FieldValue::ReadingPoint { .. }
        )
    }

    /// The number of row `key` as it is shown, without its unit; with `every`
    /// digit in millimetres, degrees and the units of the files.
    pub fn value_to_copy(&self, key: &str, every: bool) -> Option<String> {
        let rows = self.dialog()?;
        let value = &rows.iter().find(|f| f.key == key)?.value;
        if every {
            return match value {
                FieldValue::Reading { value, unit, .. } => Some(exact(match unit.quantity() {
                    crate::units::Quantity::Angle => value.to_degrees(),
                    _ => *value,
                })),
                FieldValue::ReadingPoint { v, .. } => Some(v.map(exact).join("\t")),
                _ => None,
            };
        }
        let text = Self::is_value(value).then(|| self.value_text(value))??;
        Some(parted(&text).0.to_owned())
    }

    /// Every measured value of the open window, a line each: name, value and
    /// unit, parted by tabs. Empty without any.
    pub fn values_to_copy(&self) -> String {
        let rows = self.dialog().unwrap_or_default();
        let line = |f: &crate::command::Field| {
            let text = Self::is_value(&f.value).then(|| self.value_text(&f.value))??;
            let (value, unit) = parted(&text);
            Some(format!("{}\t{value}\t{unit}\n", tr(self.lang, f.key)))
        };
        rows.iter().filter_map(line).collect()
    }

    /// Puts `text` on the system clipboard (`take_system_clipboard`).
    pub fn copy_text(&mut self, text: String) {
        self.system_clipboard = Some(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_parted_into_number_and_unit() {
        assert_eq!(parted("~12.5 mm"), ("12.5", "mm"));
        assert_eq!(parted("3 1/2"), ("3 1/2", ""));
        assert_eq!(parted("42"), ("42", ""));
        assert_eq!(exact(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(exact(1234567.0), "1234567");
    }
}
