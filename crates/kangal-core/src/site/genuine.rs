// SPDX-License-Identifier: AGPL-3.0-or-later
//! Is an answer one of the site's (docs/design/site.md, "Sending")? A host, a
//! firewall or the net of a hotel may put a page of its own in front of the
//! site, often with the status 200. Such an answer counts as none: the site
//! was not reached.

use super::notices::MOST_BYTES;
use super::{About, Answer, Step};
use serde_json::Value;

impl Answer {
    /// The answer to a question about `about`, if the site itself gave it: a
    /// success with the members promised for it, or an error with its word.
    pub fn of_site(self, about: About) -> Option<Answer> {
        let own = match (about, self.status) {
            // These two have no body.
            (About::Notices, 304) | (About::Account(Step::SignOut, _), 204) => true,
            (About::Notices, _) if self.body.len() > MOST_BYTES => false,
            (_, 200..=299) => {
                self.status == success(about) && self.json().is_some_and(|v| promised(about, &v))
            }
            (_, 400..=599) => self.error().is_some(),
            _ => false,
        };
        own.then_some(self)
    }

    /// The word of an error: `{"error": "signed_out"}`.
    pub(super) fn error(&self) -> Option<String> {
        let word = self.json()?.get("error")?.as_str()?.to_owned();
        (self.status >= 400 && !word.is_empty()).then_some(word)
    }

    /// The site does not know the sign-in any more.
    pub(super) fn is_signed_out(&self) -> bool {
        self.status == 401 && self.error().as_deref() == Some("signed_out")
    }

    fn json(&self) -> Option<Value> {
        let media = self.media.as_deref()?.split(';').next()?.trim();
        if !media.eq_ignore_ascii_case("application/json") {
            return None;
        }
        serde_json::from_slice(&self.body).ok()
    }
}

/// The status of a success with a body.
fn success(about: About) -> u16 {
    match about {
        About::Report | About::Account(Step::Answer, _) => 201,
        _ => 200,
    }
}

/// Does `v` have what the site promises?
fn promised(about: About, v: &Value) -> bool {
    let text = |key: &str| v.get(key).is_some_and(Value::is_string);
    let list = |key: &str| v.get(key).is_some_and(Value::is_array);
    let id = || text("id") || v.get("id").is_some_and(Value::is_u64);
    match about {
        About::Notices => v.get("latest").is_some() && list("notices"),
        About::Report => id() && text("url"),
        About::Account(step, _) => match step {
            Step::Code => text("device_code") && text("user_code"),
            Step::Token => text("token"),
            Step::Me => text("name") && text("email"),
            // It answers without a body.
            Step::SignOut => false,
            Step::List => list("reports"),
            Step::One => id() && text("message") && list("answers"),
            Step::Answer => text("text"),
            Step::Claim => id(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<!DOCTYPE html><title>Checking your browser</title>";

    /// Every kind of question, with a success of the site.
    const KINDS: [(About, u16, &str); 10] = [
        (About::Notices, 200, r#"{"latest": null, "notices": []}"#),
        (
            About::Report,
            201,
            r#"{"id": "K7", "url": "https://example.org/r/x"}"#,
        ),
        (
            About::Account(Step::Code, 1),
            200,
            r#"{"device_code": "d", "user_code": "K-7"}"#,
        ),
        (About::Account(Step::Token, 1), 200, r#"{"token": "okp_x"}"#),
        (
            About::Account(Step::Me, 1),
            200,
            r#"{"name": "", "email": "a@example.org"}"#,
        ),
        (About::Account(Step::SignOut, 1), 204, ""),
        (About::Account(Step::List, 1), 200, r#"{"reports": []}"#),
        (
            About::Account(Step::One, 1),
            200,
            r#"{"id": 7, "message": "m", "answers": []}"#,
        ),
        (
            About::Account(Step::Answer, 1),
            201,
            r#"{"from": "person", "text": "t"}"#,
        ),
        (About::Account(Step::Claim, 1), 200, r#"{"id": "K7"}"#),
    ];

    fn answer(status: u16, media: &str, body: &str) -> Answer {
        Answer {
            status,
            media: (!media.is_empty()).then(|| media.to_owned()),
            body: body.into(),
            ..Answer::default()
        }
    }

    #[test]
    fn what_the_site_says_is_taken() {
        let json = "application/json";
        for (about, status, body) in KINDS {
            let good = answer(status, json, body);
            assert!(good.of_site(about).is_some(), "{about:?}");
            for status in [400, 401, 404, 409, 413, 422, 429, 503] {
                let refusal = answer(
                    status,
                    "Application/JSON; charset=utf-8",
                    r#"{"error": "no"}"#,
                );
                assert!(refusal.of_site(about).is_some(), "{about:?} {status}");
            }
        }
        assert!(answer(304, "", "").of_site(About::Notices).is_some());
        assert!(answer(304, "", "").of_site(About::Report).is_none());
    }

    #[test]
    fn what_somebody_else_says_is_no_answer() {
        let (json, html) = ("application/json", "text/html; charset=utf-8");
        for (about, good, body) in KINDS {
            for (status, media, text) in [
                (200, html, PAGE),
                (201, html, PAGE),
                (good, html, body),
                (good, "", body),
                (200, "", ""),
                (200, json, ""),
                (401, html, PAGE),
                (403, html, PAGE),
                (503, html, PAGE),
                (503, json, r#"{"message": "Service Unavailable"}"#),
                (200, json, r#"{"status": "ok"}"#),
                (200, json, "[]"),
                (200, json, "null"),
                (302, json, body),
            ] {
                // Nothing can be told by a body where none is promised.
                if status == 204 {
                    continue;
                }
                let odd = answer(status, media, text);
                assert!(odd.of_site(about).is_none(), "{about:?} {status} {text}");
            }
        }
    }

    #[test]
    fn only_the_sites_own_word_ends_a_sign_in() {
        let json = "application/json";
        assert!(answer(401, json, r#"{"error": "signed_out"}"#).is_signed_out());
        for (status, media, body) in [
            (401, json, r#"{"error": "closed"}"#),
            (403, json, r#"{"error": "signed_out"}"#),
            (401, "text/html", PAGE),
            (401, json, ""),
        ] {
            assert!(
                !answer(status, media, body).is_signed_out(),
                "{status} {body}"
            );
        }
    }
}
