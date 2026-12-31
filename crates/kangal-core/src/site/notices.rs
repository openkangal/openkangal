// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the site tells everybody (docs/design/site.md, "Notices"): the
//! newest version and short notices. The answer is the same for all; which of
//! it is for this program is decided here. It comes from outside: texts are
//! cut and cleaned, and a link leads to the site itself or nowhere.

use super::address::page_of;
use super::plain;
use crate::version::{self, order};
use serde_json::Value;

/// The most that is read of an answer, in bytes and in notices.
pub(super) const MOST_BYTES: usize = 64 * 1024;
const MOST_NOTICES: usize = 20;
/// The longest title and text, in characters.
const TITLE: usize = 80;
const TEXT: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Security,
    Release,
    News,
    Event,
}

impl Kind {
    fn named(name: &str) -> Option<Kind> {
        Some(match name {
            "security" => Kind::Security,
            "release" => Kind::Release,
            "news" => Kind::News,
            "event" => Kind::Event,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Security => "security",
            Kind::Release => "release",
            Kind::News => "news",
            Kind::Event => "event",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub text: String,
    /// The page it leads to, below the address of the site: `/changelog#0.3.0`.
    pub page: Option<String>,
    /// `2027-02-01`, if it names a beginning.
    pub date: Option<String>,
}

/// A version newer than this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    /// `0.3.0`.
    pub number: String,
    /// Its name for people: `OpenKangal 0.3.0`.
    pub name: String,
    pub page: Option<String>,
    /// The version that runs has a known security fault.
    pub fault: bool,
}

/// For whom an answer is read.
pub(super) struct Reader<'a> {
    pub version: &'a str,
    /// `windows`, `macos`, `linux` or `web`.
    pub system: &'a str,
    /// `en` or `tr`.
    pub language: &'a str,
    /// `2027-02-01T09:00:00Z`.
    pub now: &'a str,
    /// The address of the site.
    pub base: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Told {
    pub newer: Option<Newer>,
    pub notices: Vec<Notice>,
}

/// The system as the site names it.
pub(super) fn system() -> &'static str {
    match std::env::consts::OS {
        _ if cfg!(target_arch = "wasm32") => "web",
        "windows" => "windows",
        "macos" => "macos",
        _ => "linux",
    }
}

/// What `answer` tells this reader; `None`: it is no answer of the site.
pub(super) fn read(answer: &[u8], reader: &Reader) -> Option<Told> {
    if answer.len() > MOST_BYTES {
        return None;
    }
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let notices = answer.get("notices")?.as_array()?;
    let mut notices: Vec<Notice> = (notices.iter().take(MOST_NOTICES))
        .filter_map(|n| notice(n, reader))
        .collect();
    notices.sort_by(|a, b| b.date.cmp(&a.date));
    Some(Told {
        newer: answer.get("latest").and_then(|l| newer(l, reader)),
        notices,
    })
}

fn newer(latest: &Value, reader: &Reader) -> Option<Newer> {
    let number = latest.get("version")?.as_str()?;
    let own = order(reader.version)?;
    if order(number)? <= own {
        return None;
    }
    let good = latest.get("oldest_good").and_then(Value::as_str);
    let security = latest.get("security").and_then(Value::as_bool);
    Some(Newer {
        number: number.to_owned(),
        name: version::display_name_of(number),
        page: page(latest.get("url"), reader.base),
        fault: security == Some(true) && good.and_then(order).is_some_and(|g| own < g),
    })
}

fn notice(n: &Value, reader: &Reader) -> Option<Notice> {
    let id = n.get("id")?.as_str().filter(|i| i.len() <= 100)?;
    let kind = Kind::named(n.get("kind")?.as_str()?)?;
    if let Some(systems) = given(n, "systems") {
        let named = |s: &Value| s.as_str() == Some(reader.system);
        if !systems.as_array()?.iter().any(named) {
            return None;
        }
    }
    if let Some(versions) = given(n, "versions") {
        if !holds(versions.as_str()?, reader.version)? {
            return None;
        }
    }
    let from = given(n, "from").map(plain::time);
    let until = given(n, "until").map(plain::time);
    // A date that cannot be read hides the notice: it may be long over.
    if from.is_some_and(|t| t.is_none_or(|t| t > reader.now))
        || until.is_some_and(|t| t.is_none_or(|t| t <= reader.now))
    {
        return None;
    }
    Some(Notice {
        id: id.to_owned(),
        kind,
        title: said(n.get("title")?, reader.language, TITLE)?,
        text: said(n.get("text")?, reader.language, TEXT)?,
        page: page(n.get("url"), reader.base),
        date: from.flatten().map(|t| t[..10].to_owned()),
    })
}

/// A member that is there and not null.
fn given<'a>(n: &'a Value, key: &str) -> Option<&'a Value> {
    n.get(key).filter(|v| !v.is_null())
}

/// The text in the person's language, else in English, on one line.
fn said(texts: &Value, language: &str, most: usize) -> Option<String> {
    let text = (texts.get(language).and_then(Value::as_str))
        .filter(|t| !t.trim().is_empty())
        .or_else(|| texts.get("en").and_then(Value::as_str))?;
    let text = plain::line(text, most);
    (!text.is_empty()).then_some(text)
}

/// A link as a page of the site; one that leads elsewhere is none.
fn page(url: Option<&Value>, base: &str) -> Option<String> {
    let url = url?.as_str()?;
    page_of(url, base)
        .or_else(|| page_of(url, ""))
        .map(str::to_owned)
}

/// Is `own` one of `versions` (`>=0.2.0, <0.3.0`)? `None`: that is no such
/// text.
fn holds(versions: &str, own: &str) -> Option<bool> {
    let own = order(own)?;
    let mut all = true;
    for part in versions.split(',') {
        let part = part.trim();
        let sign = part.trim_end_matches(|c: char| !"<>=".contains(c));
        let than = order(part[sign.len()..].trim())?;
        all &= match sign {
            ">=" => own >= than,
            "<=" => own <= than,
            ">" => own > than,
            "<" => own < than,
            "=" => own == than,
            _ => return None,
        };
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const READER: Reader = Reader {
        version: "0.2.0",
        system: "windows",
        language: "tr",
        now: "2027-02-10T00:00:00Z",
        base: "https://openkangal.com",
    };

    fn told(answer: Value) -> Told {
        read(answer.to_string().as_bytes(), &READER).unwrap()
    }

    /// The one notice `change` makes of a plain one, if it is shown.
    fn shown(change: Value) -> Option<Notice> {
        let mut n = json!({
            "id": "a", "kind": "news",
            "title": {"en": "Title", "tr": "Başlık"}, "text": {"en": "Text"},
        });
        for (key, value) in change.as_object().unwrap() {
            n[key] = value.clone();
        }
        told(json!({"latest": null, "notices": [n]})).notices.pop()
    }

    #[test]
    fn only_a_later_version_is_newer() {
        let of = |v: Value, own: &str| {
            let reader = Reader {
                version: own,
                ..READER
            };
            let answer = json!({"latest": {"version": v}, "notices": []}).to_string();
            read(answer.as_bytes(), &reader).unwrap().newer
        };
        let name = of(json!("0.3.0"), "0.2.9").unwrap().name;
        assert_eq!(name, "OpenKangal 0.3.0");
        assert!(of(json!("0.10.0"), "0.9.0").is_some());
        assert!(of(json!("0.2.0"), "0.2.0-rc.4").is_some());
        for (v, own) in [
            (json!("0.2.0"), "0.2.0"),
            (json!("0.1.9"), "0.2.0"),
            (json!("0.2.0-rc.1"), "0.2.0"),
            (json!("9.0.0<b>"), "0.2.0"),
            (json!(3), "0.2.0"),
            (json!(null), "0.2.0"),
        ] {
            assert!(of(v.clone(), own).is_none(), "{v}");
        }
        assert_eq!(
            told(json!({"latest": null, "notices": []})),
            Told::default()
        );
    }

    #[test]
    fn a_fault_is_told_only_below_the_oldest_good_version() {
        let fault = |security: bool, good: Value| {
            let latest = json!({"version": "0.3.0", "security": security, "oldest_good": good});
            let told = told(json!({"latest": latest, "notices": []}));
            told.newer.unwrap().fault
        };
        assert!(fault(true, json!("0.2.1")));
        assert!(!fault(false, json!("0.2.1")));
        assert!(!fault(true, json!("0.2.0")));
        assert!(!fault(true, json!(null)));
    }

    #[test]
    fn a_notice_is_for_its_versions_systems_and_time() {
        assert!(shown(json!({})).is_some());
        for (change, seen) in [
            (json!({"systems": ["windows", "web"]}), true),
            (json!({"systems": ["macos"]}), false),
            (json!({"systems": null, "versions": null}), true),
            (json!({"versions": ">=0.2.0, <0.3.0"}), true),
            (json!({"versions": ">0.2.0"}), false),
            (json!({"versions": "=0.2.0"}), true),
            (json!({"versions": "0.2.0"}), false),
            (json!({"versions": ""}), false),
            (json!({"from": "2027-02-01T09:00:00Z"}), true),
            (json!({"from": "2027-03-01T09:00:00Z"}), false),
            (json!({"until": "2027-02-10T00:00:00Z"}), false),
            (json!({"until": "2027-02-11T00:00:00Z"}), true),
            (json!({"until": "tomorrow"}), false),
            (json!({"kind": "advert"}), false),
            (json!({"title": {}}), false),
        ] {
            assert_eq!(shown(change.clone()).is_some(), seen, "{change}");
        }
        let dated = shown(json!({"from": "2027-02-01T09:00:00Z"})).unwrap();
        assert_eq!(dated.date.as_deref(), Some("2027-02-01"));
    }

    #[test]
    fn texts_are_plain_short_and_in_the_persons_language() {
        let n = shown(json!({"text": {"en": "a\u{202E}b\n<b>c</b>", "tr": " "}})).unwrap();
        assert_eq!(
            (n.title.as_str(), n.text.as_str()),
            ("Başlık", "ab <b>c</b>")
        );
        let long = shown(json!({"text": {"en": "é".repeat(900)}})).unwrap();
        assert_eq!(long.text.chars().count(), TEXT);
    }

    #[test]
    fn a_link_leads_to_the_site_or_nowhere() {
        let to = |url: &str| shown(json!({"url": url})).unwrap().page;
        assert_eq!(to("/changelog#0.3.0").as_deref(), Some("/changelog#0.3.0"));
        let own = "https://openkangal.com/plugins";
        assert_eq!(to(own).as_deref(), Some("/plugins"));
        for bad in [
            "https://example.org/x",
            "//example.org",
            "https://openkangal.com.example.org/",
            "https://openkangal.com@example.org/",
            "javascript:alert(1)",
            "/\\example.org",
            "",
        ] {
            assert_eq!(to(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_no_answer_is_none() {
        for odd in ["", "[]", "{}", "<html>", "{\"notices\": 3}"] {
            assert!(read(odd.as_bytes(), &READER).is_none(), "{odd}");
        }
        assert!(read(&vec![b' '; MOST_BYTES + 1], &READER).is_none());
        let many: Vec<Value> = (0..50)
            .map(|i| {
                let text = json!({"en": "x"});
                json!({"id": i.to_string(), "kind": "news", "title": text, "text": text})
            })
            .collect();
        let told = told(json!({"notices": many}));
        assert_eq!(told.notices.len(), MOST_NOTICES);
    }
}
