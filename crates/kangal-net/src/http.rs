// SPDX-License-Identifier: AGPL-3.0-or-later
//! HTTP on the desktop: one thread for each request. A redirect is not
//! followed but handed back as the answer it is, so that a sign-in never goes
//! to another address.

use crate::{may_ask, MOST_ANSWER, NOT_ENCRYPTED};
use kangal_core::site::{About, Answer, Link, Method, Reply, Request};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use ureq::http;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// How long is waited.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// For the connection.
    pub connect: Duration,
    /// For the beginning of the answer, and again for the rest of it.
    pub answer: Duration,
    /// In all; a report of 5 MB takes a while on a slow line.
    pub all: Duration,
}

impl Default for Patience {
    fn default() -> Patience {
        Patience {
            connect: Duration::from_secs(15),
            answer: Duration::from_secs(30),
            all: Duration::from_secs(180),
        }
    }
}

pub struct Http {
    agent: ureq::Agent,
    answers: Sender<Reply>,
    replies: Receiver<Reply>,
    /// So many requests are on their way.
    open: Arc<AtomicUsize>,
}

/// The most requests at a time; the program has a few at once.
const MOST_OPEN: usize = 8;

/// One request on its way, until it is dropped.
struct Open(Arc<AtomicUsize>);

impl Open {
    fn one_more(open: &Arc<AtomicUsize>) -> Option<Open> {
        let before = open.fetch_add(1, Ordering::SeqCst);
        let open = Open(open.clone());
        (before < MOST_OPEN).then_some(open)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Default for Http {
    fn default() -> Http {
        Http::new(Patience::default())
    }
}

/// What asks an address: encrypted, judged by the system, and following nothing.
/// `rest`: how long the answer may take after its beginning.
// `ring` is called deprecated for lack of post-quantum key exchange; the other
// arithmetic needs CMake and an assembler on every system that builds it.
#[allow(deprecated)]
pub(crate) fn agent(patience: Patience, rest: Duration) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .max_redirects(0)
        .https_only(!cfg!(debug_assertions))
        .http_status_as_error(false)
        .timeout_connect(Some(patience.connect))
        .timeout_recv_response(Some(patience.answer))
        .timeout_recv_body(Some(rest))
        .timeout_global(Some(patience.all))
        .build()
        .new_agent()
}

impl Http {
    pub fn new(patience: Patience) -> Http {
        let (answers, replies) = channel();
        Http {
            agent: agent(patience, patience.answer),
            answers,
            replies,
            open: Arc::default(),
        }
    }
}

impl Link for Http {
    fn start(&mut self, request: Request) {
        let (agent, answers) = (self.agent.clone(), self.answers.clone());
        let about = request.about;
        if !may_ask(&request.url) {
            log::warn!(target: "kangal_net", "the site was not asked: {NOT_ENCRYPTED}");
            return self.not_reached(about);
        }
        let Some(open) = Open::one_more(&self.open) else {
            log::warn!(target: "kangal_net", "the site was not asked: too much at a time");
            return self.not_reached(about);
        };
        let work = move || {
            let _open = open;
            let answer = fetch(&agent, request).unwrap_or_else(|why| {
                log::info!(target: "kangal_net", "the site was not reached: {why}");
                None
            });
            // Nobody waits any more when the program ends.
            let _ = answers.send(Reply { about, answer });
        };
        let thread = std::thread::Builder::new().name("site".into()).spawn(work);
        if thread.is_err() {
            self.not_reached(about);
        }
    }

    fn poll(&mut self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }
}

impl Http {
    fn not_reached(&self, about: About) {
        let answer = None;
        let _ = self.answers.send(Reply { about, answer });
    }
}

fn fetch(agent: &ureq::Agent, request: Request) -> Result<Option<Answer>, ureq::Error> {
    let method = match request.method {
        Method::Get => http::Method::GET,
        Method::Post => http::Method::POST,
        Method::Delete => http::Method::DELETE,
    };
    let mut asked = http::Request::builder()
        .method(method)
        .uri(&request.url)
        .header("User-Agent", &request.agent)
        .header("Accept", "application/json");
    if let Some(etag) = &request.etag {
        asked = asked.header("If-None-Match", etag);
    }
    if let Some(sign_in) = &request.sign_in {
        asked = asked.header("Authorization", sign_in.header());
    }
    let mut response = match request.body {
        Some(body) => {
            let asked = asked.header("Content-Type", &body.media);
            agent.run(asked.body(body.bytes)?)?
        }
        None => agent.run(asked.body(())?)?,
    };
    let head = |name: &str| {
        let value = response.headers().get(name)?;
        value.to_str().ok().map(str::to_owned)
    };
    let (etag, wait) = (head("ETag"), head("Retry-After"));
    let media = head("Content-Type");
    let status = response.status().as_u16();
    let body = response.body_mut().with_config().limit(MOST_ANSWER);
    Ok(Some(Answer {
        status,
        retry_after: crate::wait(wait),
        etag,
        media,
        body: body.read_to_vec()?,
    }))
}
