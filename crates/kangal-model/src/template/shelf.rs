// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding a template on the shelf: the templates of the open parts and of
//! the folder of own parts (docs/design/feature-templates.md, section 7).

use super::TemplateSource;

/// What a word is worth where it is found.
const NAME_WORD: u32 = 8;
const NAME_PART: u32 = 4;
const WORDS: u32 = 3;
const COMMENT: u32 = 1;

/// How well a template fits what is typed; `None`: a word is not found.
pub fn points(name: &str, words: &str, comment: &str, typed: &str) -> Option<u32> {
    let [name, words, comment] = [name, words, comment].map(str::to_lowercase);
    let typed = typed.to_lowercase();
    let mut sum = 0;
    for word in typed.split([' ', ',', ';']).filter(|w| !w.is_empty()) {
        let whole = name
            .split(|c: char| !c.is_alphanumeric())
            .any(|n| n == word);
        let of_name = match (whole, name.contains(word)) {
            (true, _) => NAME_WORD,
            (_, true) => NAME_PART,
            _ => 0,
        };
        let there = |text: &str, worth| if text.contains(word) { worth } else { 0 };
        let found = of_name + there(&words, WORDS) + there(&comment, COMMENT);
        if found == 0 {
            return None;
        }
        sum += found;
    }
    Some(sum)
}

/// The places of the templates that fit `typed`, the best first; all in
/// their order when nothing is typed.
pub fn find(sources: &[TemplateSource], typed: &str) -> Vec<usize> {
    let of = |s: &TemplateSource| {
        let t = &s.template;
        points(&t.name, &t.words, &t.comment, typed)
    };
    let fits = sources.iter().enumerate();
    let mut fits: Vec<(usize, u32)> = fits.filter_map(|(i, s)| Some((i, of(s)?))).collect();
    fits.sort_by_key(|&(_, points)| std::cmp::Reverse(points));
    fits.into_iter().map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::points;

    /// Name, words and comment of four templates.
    const SHELF: [[&str; 3]; 4] = [
        ["Boss with ribs", "plastic screw m4", "for a tapping screw"],
        ["Snap hook", "plastic clip", ""],
        ["Rib field", "stiff", "beside a boss"],
        ["Key way", "shaft", ""],
    ];

    fn found(typed: &str) -> Vec<&'static str> {
        let points = |t: &[&'static str; 3]| Some((points(t[0], t[1], t[2], typed)?, t[0]));
        let mut all: Vec<(u32, &str)> = SHELF.iter().filter_map(points).collect();
        all.sort_by_key(|&(p, _)| std::cmp::Reverse(p));
        all.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn every_word_must_be_found_and_the_name_counts_most() {
        assert_eq!(found("boss"), ["Boss with ribs", "Rib field"]);
        assert_eq!(found("plastic"), ["Boss with ribs", "Snap hook"]);
        assert_eq!(found("m4"), ["Boss with ribs"]);
        assert_eq!(found("plastic clip"), ["Snap hook"]);
        assert!(found("zz").is_empty());
        // `rib` is a word of one name and a part of the other.
        assert_eq!(found("rib"), ["Rib field", "Boss with ribs"]);
        assert_eq!(found("").len(), 4);
    }
}
