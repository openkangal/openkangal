// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a clash check does with a pair of parts (docs/design/clash.md,
//! "Rules"): the first rule that fits a pair, either way round, counts; a pair
//! none fits is checked as the check says for all.

use crate::product::{ComponentId, Product};
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a rule can ask of a part, by `product::part_id`.
pub type Parts = BTreeMap<u64, About>;

/// What is known of a part in the view of a product.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// Where it stands in the product.
    pub at: Transform,
    /// The component of the product it is shown under, then those below that
    /// one, in their own documents, down to it.
    pub path: Vec<ComponentId>,
    /// The components of the product from the top down to that component.
    pub above: Vec<ComponentId>,
    /// The instance names of those, `Pump.1\Bolt.3`.
    pub name: String,
    pub number: String,
    /// The family of the library it is of, if any.
    pub family: Option<String>,
    /// Its properties by their names, `Material` among them.
    pub properties: BTreeMap<String, String>,
}

/// Which parts one side of a rule means.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Among {
    #[default]
    Any,
    /// A component and all that is below it.
    Component(ComponentId),
    /// Those whose instance name or part number is this; `*` stands for any
    /// letters.
    Named(String),
    /// Parts of the library.
    Standard,
    /// Those with this property.
    Property { name: String, value: String },
    /// As the second side: both are in one sub-product.
    SameProduct,
}

/// What is done with the pairs a rule fits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// Not checked.
    #[default]
    LeaveOut,
    /// Nearer than this, mm, is told too.
    Clearance(f64),
    /// They may touch and cross by up to this, mm: a press fit, a seal.
    Fit(f64),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub a: Among,
    pub b: Among,
    pub action: Action,
}

/// Does `text` have the form of `pattern`, where `*` is any letters? Large
/// and small letters are the same.
pub(crate) fn like(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.to_lowercase(), text.to_lowercase());
    let mut pieces = pattern.split('*');
    let first = pieces.next().unwrap_or("");
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let mut pieces: Vec<&str> = pieces.collect();
    let Some(last) = pieces.pop() else {
        return rest.is_empty();
    };
    for piece in pieces {
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

impl Among {
    fn fits(&self, part: &About, other: &About) -> bool {
        match self {
            Among::Any => true,
            Among::Component(c) => part.above.contains(c),
            Among::Named(pattern) => {
                let mut names = part.name.split('\\');
                names.any(|n| like(pattern, n)) || like(pattern, &part.number)
            }
            Among::Standard => part.family.is_some(),
            Among::Property { name, value } => part.properties.iter().any(|(n, v)| {
                let same = n.to_lowercase() == name.to_lowercase();
                same && like(value, v)
            }),
            Among::SameProduct => {
                // One of another document, or one of the product's own.
                let document = |p: &About| p.path.first().copied().filter(|_| p.path.len() > 1);
                let own = |p: &About| p.above.iter().rev().nth(1).copied();
                (document(part).is_some() && document(part) == document(other))
                    || (own(part).is_some() && own(part) == own(other))
            }
        }
    }

    /// As it is typed and shown; `any` and the others are the words for the
    /// fixed ones.
    pub fn words(&self, p: &Product, w: &Words) -> String {
        match self {
            Among::Any => w.any.to_owned(),
            Among::Component(c) => match p.component(*c) {
                Some(c) => c.instance.clone(),
                None => w.gone.to_owned(),
            },
            Among::Named(n) => n.clone(),
            Among::Standard => w.standard.to_owned(),
            Among::Property { name, value } => format!("{name} = {value}"),
            Among::SameProduct => w.same.to_owned(),
        }
    }

    /// What `text` means: one of the fixed words, `Material = Steel`, the
    /// component of that name (kept by its number, so a new name does not
    /// matter), else a name.
    pub fn read(text: &str, p: &Product, w: &Words) -> Among {
        let text = text.trim();
        if text.is_empty() || text == "*" || text == w.any {
            return Among::Any;
        }
        if text == w.standard {
            return Among::Standard;
        }
        if text == w.same {
            return Among::SameProduct;
        }
        if let Some(c) = p.all().into_iter().find(|c| c.instance == text) {
            return Among::Component(c.id);
        }
        match text.split_once('=') {
            Some((name, value)) => Among::Property {
                name: name.trim().to_owned(),
                value: value.trim().to_owned(),
            },
            None => Among::Named(text.to_owned()),
        }
    }
}

/// The words of the sides of a rule that are no names.
#[derive(Clone, Copy, Debug)]
pub struct Words<'a> {
    pub any: &'a str,
    pub standard: &'a str,
    pub same: &'a str,
    pub gone: &'a str,
}

/// A pair and how it is checked.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ask {
    pub a: ComponentId,
    pub b: ComponentId,
    /// Nearer than this is told too, in place of what holds for all.
    pub clearance: Option<f64>,
    /// They may cross by this much.
    pub fit: Option<f64>,
}

impl Ask {
    pub fn plain((a, b): (ComponentId, ComponentId)) -> Ask {
        Ask {
            a,
            b,
            ..Ask::default()
        }
    }
}

/// The pairs that are checked, and for each rule how many pairs it took.
pub fn sort(
    pairs: &[(ComponentId, ComponentId)],
    rules: &[Rule],
    parts: &Parts,
) -> (Vec<Ask>, Vec<usize>) {
    let mut taken = vec![0; rules.len()];
    let mut out = Vec::with_capacity(pairs.len());
    let nothing = About::default();
    for &pair in pairs {
        let of = |c: ComponentId| parts.get(&c).unwrap_or(&nothing);
        let (a, b) = (of(pair.0), of(pair.1));
        let fits =
            |r: &Rule| (r.a.fits(a, b) && r.b.fits(b, a)) || (r.a.fits(b, a) && r.b.fits(a, b));
        let mut ask = Ask::plain(pair);
        if let Some(k) = rules.iter().position(fits) {
            taken[k] += 1;
            match rules[k].action {
                Action::LeaveOut => continue,
                Action::Clearance(c) => ask.clearance = Some(c),
                Action::Fit(c) => ask.fit = Some(c),
            }
        }
        out.push(ask);
    }
    (out, taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(path: &[u64], name: &str, number: &str, family: Option<&str>) -> About {
        About {
            at: Transform::default(),
            path: path.to_vec(),
            above: path[..1].to_vec(),
            name: name.into(),
            number: number.into(),
            family: family.map(str::to_owned),
            properties: BTreeMap::from([("Material".into(), "Steel".into())]),
        }
    }

    #[test]
    fn a_star_stands_for_any_letters() {
        for (pattern, text, yes) in [
            ("Bolt*", "bolt.12", true),
            ("*seal*", "Shaft seal 20", true),
            ("Bolt", "Bolt.1", false),
            ("B*t*1", "Bolt.1", true),
            ("a*a", "a", false),
            ("*", "", true),
        ] {
            assert_eq!(like(pattern, text), yes, "{pattern} {text}");
        }
    }

    #[test]
    fn the_first_rule_that_fits_either_way_round_counts() {
        let parts = Parts::from([
            (1, part(&[1], "Case.1", "Case", None)),
            (2, part(&[2, 5], "Pump.1\\Shaft.1", "Shaft", None)),
            (
                3,
                part(&[2, 6], "Pump.1\\Bolt.1", "M8x20", Some("hex_bolt")),
            ),
        ]);
        let rule = |a, b, action| Rule { a, b, action };
        let rules = [
            rule(Among::Any, Among::Standard, Action::LeaveOut),
            rule(
                Among::Component(2),
                Among::Named("case".into()),
                Action::Clearance(0.0),
            ),
            rule(
                Among::Named("Case*".into()),
                Among::Component(2),
                Action::Fit(0.1),
            ),
        ];
        let pairs = [(1, 2), (1, 3), (2, 3)];
        let (asked, taken) = sort(&pairs, &rules, &parts);
        // `case` is the part number of Case.1, whatever its letters.
        assert_eq!(taken, [2, 1, 0]);
        assert_eq!(asked.len(), 1);
        assert_eq!((asked[0].clearance, asked[0].fit), (Some(0.0), None));
        let same = [rule(Among::Any, Among::SameProduct, Action::LeaveOut)];
        let (asked, _) = sort(&pairs, &same, &parts);
        assert_eq!(
            asked.iter().map(|a| (a.a, a.b)).collect::<Vec<_>>(),
            [(1, 2), (1, 3)]
        );
    }
}
