// SPDX-License-Identifier: AGPL-3.0-or-later
//! How work that is waited for is told: by the window, and to agents by
//! `running_work`, in the same words (docs/design/long-operations.md, "While
//! one waits").

use crate::i18n::{tr, Lang};
use crate::progress::{Part, PartKind, Status};

/// What is worked on, and where it stands; `otherwise` before the work has
/// told anything: the name of the command.
pub fn doing(lang: Lang, status: &Status, otherwise: &str) -> String {
    let text = match status.line {
        "" if status.total > 0 => "progress_feature",
        "" => return otherwise.to_owned(),
        line => line,
    };
    let line = tr(lang, text)
        .replace("{feature}", &status.feature)
        .replace("{index}", &status.index.to_string())
        .replace("{place}", &place(lang, status));
    match line.trim() {
        "" => otherwise.to_owned(),
        line => format!("{line}{}", inside(lang, status.part)),
    }
}

/// What was found so far, a line each, below how much it is; nothing while
/// there is none.
pub fn found(lang: Lang, status: &Status) -> Vec<String> {
    let found = &status.found;
    if found.count == 0 {
        return Vec::new();
    }
    let count = tr(lang, "progress_found").replace("{count}", &found.count.to_string());
    let lines = found.last.iter();
    let lines = lines.map(|(kind, what)| format!("{}: {what}", tr(lang, kind)));
    std::iter::once(count).chain(lines).collect()
}

/// ` (3 of 40)`, or how many there were so far where the end is not known;
/// nothing for the only one.
pub fn place(lang: Lang, status: &Status) -> String {
    let key = match status.total {
        1 if !status.open => return String::new(),
        // Also when none is: that so many are to be done.
        _ if status.beside => "progress_place_done",
        _ if status.index == 0 => return String::new(),
        _ if status.is_counted() => "progress_place",
        _ if status.index > 1 => "progress_place_open",
        _ => return String::new(),
    };
    tr(lang, key)
        .replace("{index}", &status.index.to_string())
        .replace("{total}", &status.total.to_string())
}

/// `, 2 of 5: filling the inside`: where the work inside stands.
pub fn inside(lang: Lang, part: Option<Part>) -> String {
    let Some(part) = part else {
        return String::new();
    };
    let mut before = String::new();
    let (key, words) = match part.kind {
        PartKind::Steps if part.of > 0 => ("progress_part", ["", ""].map(str::to_owned)),
        PartKind::Steps => ("progress_part_open", ["", ""].map(str::to_owned)),
        PartKind::Percent => {
            let text = tr(lang, "progress_percent");
            return format!(", {}", text.replace("{part}", &(part.at - 1).to_string()));
        }
        PartKind::Stage { name, tried } => {
            if tried > 0 {
                let text = tr(lang, "progress_try").replace("{try}", &(tried + 1).to_string());
                before = format!(", {text}");
            }
            let key = match part.of {
                0 => "progress_stage_open",
                _ => "progress_stage",
            };
            (key, [tr(lang, name).to_owned(), String::new()])
        }
        PartKind::Round { left, aim } if left.is_finite() && aim > 0.0 => {
            ("progress_round_left", [left, aim].map(share_text))
        }
        PartKind::Round { .. } => ("progress_round", ["", ""].map(str::to_owned)),
    };
    let text = tr(lang, key)
        .replace("{part}", &part.at.to_string())
        .replace("{parts}", &part.of.to_string())
        .replace("{name}", &words[0])
        .replace("{left}", &words[0])
        .replace("{aim}", &words[1]);
    format!("{before}, {text}")
}

/// A share as percent, with two digits that count.
fn share_text(share: f64) -> String {
    let p = 100.0 * share;
    let digits = match p {
        p if p >= 10.0 => 0,
        p if p >= 1.0 => 1,
        p if p >= 0.1 => 2,
        p if p >= 0.01 => 3,
        _ => 4,
    };
    format!("{p:.digits$} %")
}

/// How much is done, from 0 to 1; `None` when it is not known.
pub fn share(status: &Status) -> Option<f32> {
    status.done().map(|d| f32::from(d) / 1000.0)
}

/// A time of waiting: `8 s`, `2 min 5 s`, `1 h 12 min`.
pub fn time(seconds: u64) -> String {
    match seconds {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min {} s", s / 60, s % 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// After so long somebody who waits is told that all is well (s).
const QUIET: u64 = 20;
/// Without a sign for so long nobody can say that (s).
const SILENT: u64 = 60;

/// The quiet line below: `waited` seconds in all, `step` since the last step
/// told, `sign` since any sign of the work.
///
/// Decision: it never says more than is known. A panel that turns shows that
/// the window lives, not the work; so a work that has been silent for a minute
/// is told as that.
pub fn quiet_line(lang: Lang, waited: u64, step: u64, sign: u64) -> Option<String> {
    let silent = step.min(waited);
    let key = match () {
        () if sign.min(waited) >= SILENT => "progress_no_sign",
        () if silent >= SILENT => "progress_no_step",
        () if waited >= QUIET => "progress_alive",
        () => return None,
    };
    Some(tr(lang, key).replace("{time}", &time(silent)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts are those of the commands crate; these stand for them.
    fn texts(key: &str) -> Option<(&'static str, &'static str)> {
        let text = match key {
            "progress_feature" => "Updating {feature}{place}",
            "progress_place" => " ({index} of {total})",
            "progress_place_done" => " ({index} of {total} done)",
            "progress_place_open" => ", {index} so far",
            "progress_part" => "step {part} of {parts}",
            "progress_part_open" => "step {part}",
            "progress_stage" => "{part} of {parts}: {name}",
            "progress_try" => "try {try}",
            "progress_round_left" => "round {part}: {left} off, {aim} wanted",
            _ => return None,
        };
        Some((text, ""))
    }

    #[test]
    fn only_what_is_known_is_counted_and_the_only_one_is_not() {
        crate::i18n::set_texts(texts);
        let mut s = Status::default();
        let doing = |s: &Status| doing(Lang::En, s, "Pad");
        assert_eq!(doing(&s), "Pad");
        s.begin("", Some(1));
        s.reach("Pad.1", 1);
        assert_eq!(doing(&s), "Updating Pad.1");
        s.begin("", Some(4));
        s.reach("Pad.1", 3);
        assert_eq!(doing(&s), "Updating Pad.1 (3 of 4)");
        let steps = PartKind::Steps;
        let part = |kind, at, of| Part { kind, at, of };
        s.inside(part(steps, 2, 6));
        assert_eq!(doing(&s), "Updating Pad.1 (3 of 4), step 2 of 6");
        s.inside(part(steps, 7, 9));
        assert_eq!(doing(&s), "Updating Pad.1 (3 of 4), step 7");
        s.reach("Pad.1", 5);
        assert_eq!(doing(&s), "Updating Pad.1, 5 so far");
        let name = "the skin";
        s.inside(part(PartKind::Stage { name, tried: 0 }, 1, 5));
        assert_eq!(doing(&s), "Updating Pad.1, 5 so far, 1 of 5: the skin");
        s.reach("Pad.1", 5);
        s.inside(part(PartKind::Stage { name, tried: 2 }, 1, 5));
        let text = "Updating Pad.1, 5 so far, try 3, 1 of 5: the skin";
        assert_eq!(doing(&s), text);
        s.reach("Pad.1", 5);
        let (left, aim) = (0.0312, 0.001);
        s.inside(part(PartKind::Round { left, aim }, 40, 0));
        let text = "Updating Pad.1, 5 so far, round 40: 3.1 % off, 0.10 % wanted";
        assert_eq!(doing(&s), text);
    }

    #[test]
    fn of_works_side_by_side_the_done_ones_are_told() {
        crate::i18n::set_texts(texts);
        let mut s = Status::default();
        s.begin("", Some(4));
        (s.feature, s.beside) = ("A".to_owned(), true);
        assert_eq!(doing(Lang::En, &s, ""), "Updating A (0 of 4 done)");
        s.index = 3;
        assert_eq!(doing(Lang::En, &s, ""), "Updating A (3 of 4 done)");
    }

    #[test]
    fn times_are_told_in_two_units() {
        assert_eq!([8, 125, 4320].map(time), ["8 s", "2 min 5 s", "1 h 12 min"]);
    }

    #[test]
    fn a_silent_work_is_not_told_as_well() {
        crate::i18n::set_texts(texts);
        let line = |w, step, sign| quiet_line(Lang::En, w, step, sign);
        assert_eq!(line(19, 19, 19), None);
        assert_eq!(line(30, 30, 1).as_deref(), Some("progress_alive"));
        assert_eq!(line(130, 125, 1).as_deref(), Some("progress_no_step"));
        assert_eq!(line(130, 125, 90).as_deref(), Some("progress_no_sign"));
        // A step told a moment ago is a sign.
        assert_eq!(line(900, 2, 2).as_deref(), Some("progress_alive"));
    }
}
