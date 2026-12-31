// SPDX-License-Identifier: AGPL-3.0-or-later
//! A problem report before it is sent (docs/design/site.md, "The report"):
//! what the person writes, what the program tells of itself, and the extras
//! with a tick each, off at first. What is shown is what is sent: both are
//! [`Draft::parts`]. The part and the journal are never in it.

use super::link::{Answer, Body};
use serde_json::Value;

/// What the site takes at most: of `report.json`, of the picture, of the
/// message in characters, and in all.
const MOST_FACTS: usize = 512 * 1024;
const MOST_PICTURE: usize = 4 * 1024 * 1024;
const MOST_PIXELS: u32 = 8000;
const MOST_MESSAGE: usize = 10_000;
pub const MOST_BYTES: usize = 5 * 1024 * 1024;
/// Of that for the heads of the parts.
const FORM_BYTES: usize = 4096;

/// How far a report is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The person writes; also again after a sending that failed.
    Writing,
    Sending,
    /// It was not taken: why (a text key). It can be changed, sent again and
    /// kept as a file.
    Failed(Failure),
    /// It arrived. The page on which the person can follow it.
    Sent(Option<String>),
}

/// Why the site did not take a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    /// A text key.
    pub why: &'static str,
    /// The site takes reports again after so many minutes, if it said so.
    pub minutes: Option<u64>,
}

impl Failure {
    /// Of an answer that is no 201; `None`: the site was not reached.
    pub(super) fn of(answer: Option<&Answer>) -> Failure {
        let why = match answer.map(|a| a.status) {
            None => "site_failed_unreached",
            Some(401) => "site_failed_signed_out",
            Some(413) => "site_failed_large",
            Some(422) => "site_failed_form",
            Some(429) => "site_failed_often",
            Some(503) => "site_failed_closed",
            Some(_) => "site_failed_other",
        };
        let wait = answer.and_then(|a| a.retry_after);
        Failure {
            why,
            minutes: wait.map(|s| s.div_ceil(60).max(1)),
        }
    }
}

/// One piece of a report, as it is sent and shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    /// Its name in the form that is sent.
    pub name: &'static str,
    /// Its name as a file.
    pub file: &'static str,
    pub media: &'static str,
    pub bytes: &'a [u8],
}

impl<'a> Part<'a> {
    /// What it says; `None` for a picture.
    pub fn text(&self) -> Option<&'a str> {
        let is_text = !self.media.starts_with("image/");
        is_text
            .then(|| std::str::from_utf8(self.bytes).ok())
            .flatten()
    }
}

/// A report being written.
#[derive(Clone, Debug)]
pub struct Draft {
    /// What the person did and what happened.
    pub message: String,
    pub email: String,
    pub with_log: bool,
    pub with_picture: bool,
    pub with_email: bool,
    /// It goes in the name of the person who is signed in. The site knows the
    /// address then, so none goes along.
    pub with_account: bool,
    /// `report.json` and the log as they were when the report was begun, so
    /// that what was read is what goes.
    facts: String,
    log: String,
    language: &'static str,
    /// A PNG of the view.
    picture: Option<Vec<u8>>,
    pub(super) state: State,
    /// Its window was closed while it was being sent.
    pub(super) away: bool,
}

impl Draft {
    pub(super) fn new(facts: Value, log: String, language: &'static str) -> Draft {
        Draft {
            message: String::new(),
            email: String::new(),
            with_log: false,
            with_picture: false,
            with_email: false,
            with_account: false,
            facts: fitted(facts),
            log,
            language,
            picture: None,
            state: State::Writing,
            away: false,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Can it still be changed?
    pub fn is_open(&self) -> bool {
        matches!(self.state, State::Writing | State::Failed(_))
    }

    /// The picture is wanted and not there yet: the front end takes one.
    pub fn wants_picture(&self) -> bool {
        self.with_picture && self.picture.is_none() && self.is_open()
    }

    fn gives_email(&self) -> bool {
        self.with_email && !self.with_account
    }

    pub fn set_picture(&mut self, png: Vec<u8>) {
        self.picture = Some(png);
    }

    /// Everything that goes, in order, and nothing else goes.
    pub fn parts(&self) -> Vec<Part<'_>> {
        fn text<'a>(
            name: &'static str,
            file: &'static str,
            media: &'static str,
            text: &'a str,
        ) -> Part<'a> {
            Part {
                name,
                file,
                media,
                bytes: text.as_bytes(),
            }
        }
        let plain = "text/plain; charset=utf-8";
        let mut out = vec![
            text("message", "message.txt", plain, self.message.trim()),
            text("report", "report.json", "application/json", &self.facts),
            text("language", "language.txt", plain, self.language),
        ];
        if self.with_log {
            out.push(text("log", crate::name::LOG_FILE, plain, &self.log));
        }
        if let Some(png) = self.picture.as_ref().filter(|_| self.with_picture) {
            out.push(Part {
                name: "screenshot",
                file: "screenshot.png",
                media: "image/png",
                bytes: png,
            });
        }
        if self.gives_email() {
            out.push(text("email", "email.txt", plain, self.email.trim()));
        }
        out
    }

    /// Why it cannot be sent as it stands (a text key).
    pub fn problem(&self) -> Option<&'static str> {
        if self.message.trim().is_empty() {
            return Some("err_site_no_message");
        }
        if self.message.trim().chars().count() > MOST_MESSAGE {
            return Some("err_site_message_long");
        }
        let mail = self.email.trim();
        let has_mail = mail.split_once('@').is_some_and(|(a, b)| {
            !a.is_empty() && !b.is_empty() && !mail.contains(char::is_whitespace)
        });
        if self.gives_email() && !has_mail {
            return Some("err_site_email");
        }
        if self.wants_picture() {
            return Some("err_site_picture");
        }
        let picture = self.picture.as_ref().filter(|_| self.with_picture);
        if picture.is_some_and(|p| p.len() > MOST_PICTURE || !small_enough(p)) {
            return Some("err_site_picture_large");
        }
        let size: usize = self.parts().iter().map(|p| p.bytes.len()).sum();
        if size > MOST_BYTES - FORM_BYTES || self.facts.len() > MOST_FACTS {
            return Some("err_site_too_large");
        }
        None
    }

    /// The parts as one form (`multipart/form-data`, RFC 7578).
    pub(super) fn form(&self) -> Body {
        let parts = self.parts();
        let within = |b: &str| {
            let b = b.as_bytes();
            parts
                .iter()
                .any(|p| p.bytes.windows(b.len()).any(|w| w == b))
        };
        let boundary = (0u32..)
            .map(|n| format!("{}-{n:08}", crate::name::WORD))
            .find(|b| !within(b))
            .unwrap_or_default();
        let mut bytes = Vec::new();
        for p in &parts {
            let file = match p.name {
                "log" | "screenshot" | "report" => format!("; filename=\"{}\"", p.file),
                _ => String::new(),
            };
            let head = format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"{file}\r\n\
                 Content-Type: {}\r\n\r\n",
                p.name, p.media
            );
            bytes.extend_from_slice(head.as_bytes());
            bytes.extend_from_slice(p.bytes);
            bytes.extend_from_slice(b"\r\n");
        }
        bytes.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        Body {
            media: format!("multipart/form-data; boundary={boundary}"),
            bytes,
        }
    }

    /// The parts as one archive, to keep.
    pub(super) fn archive(&self) -> Vec<u8> {
        let files = self.parts().into_iter();
        let files: Vec<(String, Vec<u8>)> = files
            .map(|p| (p.file.to_owned(), p.bytes.to_vec()))
            .collect();
        crate::diag::zip::write(&files, crate::platform::now_secs())
    }
}

/// Is the PNG no wider and no higher than the site takes?
fn small_enough(png: &[u8]) -> bool {
    let number = |at: usize| {
        let four = png.get(at..at + 4)?;
        Some(u32::from_be_bytes(four.try_into().ok()?))
    };
    // Its first chunk begins with both.
    [16, 20]
        .iter()
        .all(|at| number(*at).is_none_or(|n| n <= MOST_PIXELS))
}

/// `report.json` as text, its lists cut from the end until the site takes it:
/// a very large document has thousands of timings. It says so itself.
fn fitted(mut facts: Value) -> String {
    const LISTS: [&str; 3] = [
        "/update/last/slowest",
        "/failed_features",
        "/recent_actions",
    ];
    let length = |v: &Value| v.to_string().len();
    loop {
        let text = serde_json::to_string_pretty(&facts).unwrap_or_default();
        if text.len() <= MOST_FACTS {
            return text;
        }
        let longest = (LISTS.iter())
            .filter(|at| {
                let list = facts.pointer(at).and_then(Value::as_array);
                list.is_some_and(|l| !l.is_empty())
            })
            .max_by_key(|at| facts.pointer(at).map_or(0, length));
        let Some(at) = longest else {
            return text;
        };
        if let Some(list) = facts.pointer_mut(at).and_then(Value::as_array_mut) {
            list.truncate(list.len() / 2);
        }
        facts["shortened"] = Value::Bool(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn draft() -> Draft {
        let mut d = Draft::new(json!({"a": 1}), "a line".into(), "en");
        d.message = "The hole is gone.\n".into();
        d
    }

    fn names(d: &Draft) -> Vec<&'static str> {
        d.parts().iter().map(|p| p.name).collect()
    }

    #[test]
    fn an_extra_goes_only_with_its_tick() {
        let mut d = draft();
        d.email = "a@example.org".into();
        d.set_picture(vec![1, 2, 3]);
        assert_eq!(names(&d), ["message", "report", "language"]);
        d.with_log = true;
        d.with_picture = true;
        d.with_email = true;
        let all = [
            "message",
            "report",
            "language",
            "log",
            "screenshot",
            "email",
        ];
        assert_eq!(names(&d), all);
        d.with_picture = false;
        assert!(!names(&d).contains(&"screenshot"));
        d.with_account = true;
        assert!(!names(&d).contains(&"email"), "the site knows it");
    }

    #[test]
    fn it_says_what_is_missing() {
        let mut d = draft();
        assert_eq!(d.problem(), None);
        d.with_email = true;
        for bad in ["", "a", "@example.org", "a @example.org"] {
            d.email = bad.into();
            assert_eq!(d.problem(), Some("err_site_email"), "{bad}");
        }
        d.with_email = false;
        d.with_picture = true;
        assert_eq!(d.problem(), Some("err_site_picture"));
        d.set_picture(vec![0; MOST_PICTURE + 1]);
        assert_eq!(d.problem(), Some("err_site_picture_large"));
        d.set_picture(vec![0; MOST_PICTURE]);
        assert_eq!(d.problem(), None);
        let mut wide = vec![0; 24];
        wide[16..20].copy_from_slice(&8001u32.to_be_bytes());
        d.set_picture(wide);
        assert_eq!(d.problem(), Some("err_site_picture_large"));
        d.with_picture = false;
        d.message = "é".repeat(MOST_MESSAGE);
        assert_eq!(d.problem(), None);
        d.message.push('é');
        assert_eq!(d.problem(), Some("err_site_message_long"));
        d.message = "  ".into();
        assert_eq!(d.problem(), Some("err_site_no_message"));
    }

    #[test]
    fn the_report_of_a_very_large_document_is_shortened() {
        let step = |i: usize| json!({"feature": format!("Pad.{i}"), "ms": 0.1, "ran": true});
        let many: Vec<Value> = (0..20_000).map(step).collect();
        let facts = json!({
            "openkangal_bug_report": 1,
            "update": {"last": {"features": 20_000, "slowest": many}},
            "failed_features": [{"feature": "Hole.3"}],
        });
        assert!(facts.to_string().len() > MOST_FACTS);
        let text = Draft::new(facts, String::new(), "en").facts;
        assert!(text.len() <= MOST_FACTS && text.len() > MOST_FACTS / 4);
        let kept: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(kept["openkangal_bug_report"], 1);
        assert_eq!(kept["shortened"], true);
        assert_eq!(kept["update"]["last"]["features"], 20_000);
        // The slowest come first and stay.
        assert_eq!(kept["update"]["last"]["slowest"][0]["feature"], "Pad.0");
        assert_eq!(kept["failed_features"][0]["feature"], "Hole.3");
        assert!(!draft().facts.contains("shortened"));
    }

    #[test]
    fn the_form_holds_the_parts_between_a_boundary_of_its_own() {
        let mut d = draft();
        d.message = "openkangal-00000000".into();
        let form = d.form();
        let boundary = form.media.split("boundary=").nth(1).unwrap();
        assert_eq!(boundary, "openkangal-00000001");
        let text = String::from_utf8(form.bytes).unwrap();
        assert_eq!(text.matches(&format!("--{boundary}\r\n")).count(), 3);
        assert!(text.ends_with(&format!("--{boundary}--\r\n")));
        assert!(text.contains(
            "name=\"message\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nopenkangal-00000000\r\n"
        ));
        assert!(text.contains("name=\"report\"; filename=\"report.json\"\r\n"));
    }

    #[test]
    fn the_archive_holds_what_would_be_sent() {
        let d = draft();
        let kept = crate::diag::zip::read(&d.archive()).unwrap();
        let sent = d
            .parts()
            .into_iter()
            .map(|p| (p.file.to_owned(), p.bytes.to_vec()));
        assert_eq!(kept, sent.collect::<Vec<_>>());
    }
}
