// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of instances (docs/design/product-tree.md section 3): what
//! they are numbered under, and the short form a standard part's instances
//! have of its long part number.

/// The name an instance is numbered under and its number: `Bolt` and 2 of
/// `Bolt.2`.
pub fn numbered(instance: &str) -> Option<(&str, u32)> {
    let (stem, number) = instance.rsplit_once('.')?;
    Some((stem, number.parse().ok()?))
}

/// The name `instance` is numbered under when it is a short form of
/// `part_number`: some of its words (`M3x10 ISO 4762` of `Socket head cap
/// screw ISO 4762 - M3 x 10`). A single word is no such form: it may be the
/// part number of before.
pub fn short_form<'a>(instance: &'a str, part_number: &str) -> Option<&'a str> {
    let (stem, _) = numbered(instance)?;
    if stem == part_number || stem.split_whitespace().count() < 2 {
        return None;
    }
    let known = squeezed(part_number);
    let all = stem
        .split_whitespace()
        .all(|word| known.contains(&squeezed(word)));
    all.then_some(stem)
}

/// `text` in lower case without its spaces: `M3 x 10` reads as `M3x10`.
pub fn squeezed(text: &str) -> String {
    let letters = text.chars().filter(|c| !c.is_whitespace());
    letters.flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_of_the_part_number_are_a_short_form() {
        let long = "Socket head cap screw ISO 4762 - M3 x 10 - 8.8";
        assert_eq!(numbered("Bolt.12"), Some(("Bolt", 12)));
        assert_eq!(numbered("Bolt.a"), None);
        assert_eq!(short_form("M3x10 ISO 4762.3", long), Some("M3x10 ISO 4762"));
        assert_eq!(short_form("M3x12 ISO 4762.3", long), None);
        assert_eq!(short_form("Screw.3", long), None);
        assert_eq!(short_form("Left hinge.1", long), None);
        assert_eq!(short_form(&format!("{long}.1"), long), None);
    }
}
