// SPDX-License-Identifier: AGPL-3.0-or-later
//! A good verdict stands on a value that something caused
//! (docs/design/nothing-acts.md).

use super::{FormValues, Weight};

/// That `text` is good news, when `value`, which it judges, is there at all; else that
/// nothing acted. `what` names the value: `the largest stress`.
pub fn good(what: &str, value: f64, text: impl Into<String>) -> (Weight, String) {
    if value != 0.0 && value.is_finite() {
        return (Weight::Good, text.into());
    }
    let text = format!("Nothing is judged: {what} is 0, so nothing acted. Look at the loads.");
    (Weight::Warning, text)
}

impl FormValues {
    /// Says `text` as [`good`] does.
    #[must_use]
    pub fn say_good(self, what: &str, value: f64, text: impl Into<String>) -> FormValues {
        let (weight, text) = good(what, value, text);
        self.say(weight, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_not_good() {
        assert_eq!(good("the stress", 1e-3, "It holds.").0, Weight::Good);
        assert_eq!(good("the stress", -4.0, "It holds.").1, "It holds.");
        for none in [0.0, f64::NEG_INFINITY, f64::NAN] {
            let (weight, text) = good("the stress", none, "It holds.");
            assert_eq!(weight, Weight::Warning);
            assert!(text.contains("the stress is 0") && !text.contains("holds"));
        }
    }
}
