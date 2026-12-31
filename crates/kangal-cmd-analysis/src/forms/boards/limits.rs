// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuit Board study: how much of each limit is used up, in one table with
//! the worst first.

use crate::analysis::{FormCell, FormValues, Settings};
use kangal_boards::Cooled;

/// `values` with the table; what they know of lives counts too.
pub(super) fn told(
    values: FormValues,
    s: &Settings,
    parts: &[(Settings, &str)],
    found: &Cooled,
) -> FormValues {
    let around = s.get("around");
    let mut all: Vec<(String, &str, f64)> = Vec::new();
    for ((own, name), heat) in parts.iter().zip(&found.parts) {
        let room = own.get("hottest") - around;
        // Of a limit below the surroundings there is no share.
        if room > 0.0 {
            let used = (heat.junction - around) / room;
            all.push(((*name).to_owned(), "Warmth of the junction", used));
        }
    }
    let wanted = s.get("years");
    for row in values.tables.get("lasts").into_iter().flatten() {
        if let [FormCell::Text(name), FormCell::Text(way), _, FormCell::Number(years), ..] =
            &row[..]
        {
            let what = match way.as_str() {
                "Solder" => "Life of the solder",
                _ => "Life of the holes",
            };
            all.push((name.clone(), what, wanted / years));
        }
    }
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let row = |(name, what, used): (String, &str, f64)| -> Vec<FormCell> {
        vec![name.into(), what.to_owned().into(), used.into()]
    };
    values.table("used", all.into_iter().map(row).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, BOARD, BOARD_PART};
    use kangal_boards::PartHeat;

    #[test]
    fn the_limit_used_most_stands_first() {
        let s = Filled::usual(&BOARD).settings;
        let own = Filled::usual(&BOARD_PART).settings;
        let half = 0.5 * (own.get("hottest") + s.get("around"));
        let heat = PartHeat {
            junction: half,
            ..PartHeat::default()
        };
        let found = Cooled {
            parts: vec![heat],
            ..Cooled::default()
        };
        let life = vec![
            "U1".to_owned().into(),
            "Solder".to_owned().into(),
            5.0.into(),
            // Ten are wanted.
            8.0.into(),
            20.0.into(),
        ];
        let values = FormValues::of(&BOARD).table("lasts", vec![life]);
        let v = told(values, &s, &[(own, "U1")], &found);
        assert!(v.fits(&BOARD));
        let used = &v.tables["used"];
        assert_eq!(used[0][2], 1.25.into());
        assert_eq!(used.len(), 2);
        match used[1][2] {
            FormCell::Number(v) => assert!((v - 0.5).abs() < 1e-12),
            _ => panic!("no number"),
        }
    }
}
