// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a product is not here (docs/design/assembly.md, "What is not
//! here"): the components whose document is not shown, and the parts without
//! a solid, each with the reason. The view of the product finds them when it
//! is made; every check and every sum over the product asks this one list
//! and names what it could not look at.

use crate::asm_flexible::inner_of;
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::product::{component_of, is_root_item, ComponentId, Product};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Why a component is not here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    /// Its file was not found.
    NoFile,
    /// Another document lies at this place, under its name.
    OtherDocument(String),
    /// Its file is being looked for.
    Searching,
    /// It contains the product.
    Cycle,
    /// It is not loaded, by choice (unloaded.rs); true: it is a product, whose
    /// parts are not known.
    Unloaded(bool),
    /// The row or the version it is to show is not there, and what it was
    /// called.
    Variant(crate::variant::Lost, String),
    /// Its geometry is still being computed.
    Computing,
    /// It has no body; the feature that failed, and why, if one did.
    NoBody(Option<String>),
    /// It has bodies, all of them hidden in its document.
    Hidden,
    /// It has surfaces, curves or points only.
    NoSolid,
    /// Its solids are those of an earlier state: a feature failed (which,
    /// and why), or changes wait for Update.
    Earlier(Option<String>),
}

impl Why {
    /// Is its document not there, so that nothing is known of it?
    pub fn is_document(&self) -> bool {
        matches!(
            self,
            Why::NoFile
                | Why::OtherDocument(_)
                | Why::Searching
                | Why::Cycle
                | Why::Unloaded(_)
                | Why::Variant(..)
        )
    }

    pub fn text(&self, lang: Lang) -> String {
        let (key, more) = match self {
            Why::NoFile => ("absent_no_file", None),
            Why::OtherDocument(at) => ("absent_other", Some(at)),
            Why::Searching => ("absent_searching", None),
            Why::Cycle => ("absent_cycle", None),
            Why::Unloaded(false) => ("absent_unloaded", None),
            Why::Unloaded(true) => ("absent_unloaded_parts", None),
            Why::Variant(why, name) => (why.key(), Some(name)),
            Why::Computing => ("absent_computing", None),
            Why::NoBody(None) => ("absent_no_body", None),
            Why::NoBody(Some(why)) => ("absent_failed", Some(why)),
            Why::Hidden => ("absent_hidden", None),
            Why::NoSolid => ("absent_no_solid", None),
            Why::Earlier(None) => ("absent_waits", None),
            Why::Earlier(Some(why)) => ("absent_earlier", Some(why)),
        };
        let text = tr(lang, key);
        more.map_or_else(|| text.to_owned(), |m| text.replacen("{}", m, 1))
    }
}

/// A component of a product that is not here, or not as it should be.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Absent {
    /// The component of the product it is, or is below of.
    pub component: ComponentId,
    /// Its instance name, below those of the sub-products: `Pump.1\Shaft.1`.
    pub instance: String,
    pub why: Why,
}

impl Absent {
    pub fn text(&self, lang: Lang) -> String {
        self.missed(lang).to_string()
    }

    /// In words, to show or to keep with an answer.
    pub fn missed(&self, lang: Lang) -> Missed {
        Missed {
            component: self.instance.clone(),
            reason: self.why.text(lang),
        }
    }
}

/// What a check or a sum could not look at, in words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Missed {
    pub component: String,
    pub reason: String,
}

impl fmt::Display for Missed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.component, self.reason)
    }
}

/// Those of `list` that concern `items` (view ids of components), each once:
/// the component itself or what is below it. None given, or the product
/// itself: all.
pub fn of(p: &Product, list: &[Absent], items: &[FeatureId]) -> Vec<Absent> {
    if items.is_empty() || items.iter().any(|f| is_root_item(*f)) {
        return list.to_vec();
    }
    let concerns = |a: &&Absent| {
        items.iter().any(|f| {
            let item = component_of(*f);
            // What is inside a flexible instance is told with the instance.
            let item = inner_of(item).map_or(item, |(holder, _)| holder);
            a.component == item || p.child_in(Some(item), a.component).is_some()
        })
    };
    list.iter().filter(concerns).cloned().collect()
}

/// How many are named in one line; the others are counted.
const NAMED: usize = 4;

/// In one line: `Shaft.1: no file; Pin.2: no body`.
pub fn line(list: &[Missed]) -> String {
    let named: Vec<String> = list.iter().take(NAMED).map(Missed::to_string).collect();
    let mut out = named.join("; ");
    let more = list.len().saturating_sub(NAMED);
    if more > 0 {
        out += &format!("; +{more}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::product::{root_item, view_id};

    fn pin(k: ComponentId) -> Absent {
        Absent {
            component: k,
            instance: format!("Pin.{k}"),
            why: Why::NoFile,
        }
    }

    #[test]
    fn a_line_names_the_first_and_counts_the_others() {
        let pin = |k| Missed {
            component: format!("Pin.{k}"),
            reason: "no file".into(),
        };
        let list: Vec<Missed> = (1..=6).map(pin).collect();
        let text = line(&list);
        assert!(text.starts_with("Pin.1: "), "{text}");
        assert!(text.contains("Pin.4: "), "{text}");
        assert!(!text.contains("Pin.5") && text.ends_with("; +2"), "{text}");
        assert_eq!(line(&[]), "");
    }

    #[test]
    fn a_choice_asks_only_for_what_it_holds() {
        let list = [pin(1), pin(2)];
        let p = Product::default();
        assert_eq!(of(&p, &list, &[]).len(), 2);
        let one = view_id(2, 0);
        assert_eq!(of(&p, &list, &[one, one]), [pin(2)]);
        assert_eq!(of(&p, &list, &[root_item()]).len(), 2);
    }
}
