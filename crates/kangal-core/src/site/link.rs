// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way to the network (docs/design/site.md, "Sending"): the window has a
//! [`Link`] and carries out what the session asks for (`kangal-net`); tests
//! answer with one of their own.

use super::account::Step;
use std::fmt;

/// What a request is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// The newest version and the notices for everybody.
    Notices,
    /// A problem report the person sends.
    Report,
    /// The account of the person, and to which sign-in it belongs.
    Account(Step, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
}

/// Something asked of the site. The link sends this and nothing more that
/// tells who asks, no cookie, and follows no redirect.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub about: About,
    pub method: Method,
    pub url: String,
    /// For the head `User-Agent`: the program and its version.
    pub agent: String,
    /// The mark of the answer that is known already (`If-None-Match`).
    pub etag: Option<String>,
    pub body: Option<Body>,
    /// The account of the person who is signed in; none is ever needed.
    pub sign_in: Option<SignIn>,
}

/// What shows the site that this machine is signed in. It is a secret: it is
/// not printed.
#[derive(Clone, PartialEq, Eq)]
pub struct SignIn(pub String);

impl SignIn {
    /// The head `Authorization`.
    pub fn header(&self) -> String {
        format!("Bearer {}", self.0)
    }
}

impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignIn(..)")
    }
}

#[derive(Clone, PartialEq)]
pub struct Body {
    /// Its media type, for the head `Content-Type`.
    pub media: String,
    pub bytes: Vec<u8>,
}

/// What came of a request.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub about: About,
    /// `None`: the site was not reached.
    pub answer: Option<Answer>,
}

/// What the site answered.
#[derive(Clone, Default, PartialEq)]
pub struct Answer {
    pub status: u16,
    /// The head `Retry-After`, in seconds.
    pub retry_after: Option<u64>,
    /// The head `ETag`.
    pub etag: Option<String>,
    /// The head `Content-Type`.
    pub media: Option<String>,
    pub body: Vec<u8>,
}

// Bodies may hold secrets: only their size is printed.
impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Body({}, {} bytes)", self.media, self.bytes.len())
    }
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Answer({}, {} bytes)", self.status, self.body.len())
    }
}

/// Carries requests out beside the window. Every request gets one reply,
/// also when nothing answers: a link gives up by itself after a while.
pub trait Link {
    fn start(&mut self, request: Request);
    /// A reply that has come in, if any.
    fn poll(&mut self) -> Option<Reply>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_not_printed() {
        let secret = "okp_secret";
        let bytes = secret.as_bytes().to_vec();
        let request = Request {
            about: About::Report,
            method: Method::Post,
            url: "https://example.org".into(),
            agent: String::new(),
            etag: None,
            body: Some(Body {
                media: "text/plain".into(),
                bytes: bytes.clone(),
            }),
            sign_in: Some(SignIn(secret.into())),
        };
        let reply = Reply {
            about: About::Report,
            answer: Some(Answer {
                status: 200,
                body: bytes,
                ..Answer::default()
            }),
        };
        let printed = format!("{request:?} {reply:?}");
        assert!(!printed.contains(secret) && !printed.contains("111, 107"));
    }
}
