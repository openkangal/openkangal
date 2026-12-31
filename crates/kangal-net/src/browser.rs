// SPDX-License-Identifier: AGPL-3.0-or-later
//! `fetch` in the web build. The browser sends its own `User-Agent` and lets
//! no page change it. A site at another address has to allow this one (CORS),
//! with the heads `Authorization`, `Content-Type` and `If-None-Match`, and to
//! show `ETag` and `Retry-After`.

use crate::{may_ask, MOST_ANSWER, NOT_ENCRYPTED};
use kangal_core::site::{Answer, Link, Method, Reply, Request};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, Headers, RequestCredentials, RequestInit, RequestMode};

const TOO_LONG: &str = "the answer is too long";

/// How long is waited in all, in milliseconds.
const PATIENCE: u32 = 180_000;

#[derive(Default)]
pub struct Fetch(Rc<RefCell<VecDeque<Reply>>>);

impl Link for Fetch {
    fn start(&mut self, request: Request) {
        let replies = self.0.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let about = request.about;
            let answer = fetch(request).await.map_err(|why| {
                let why = why.as_string().unwrap_or_default();
                log::info!(target: "kangal_net", "the site was not reached {why}");
            });
            let answer = answer.ok();
            replies.borrow_mut().push_back(Reply { about, answer });
        });
    }

    fn poll(&mut self) -> Option<Reply> {
        self.0.borrow_mut().pop_front()
    }
}

/// The body, piece by piece: one that grows over [`MOST_ANSWER`] is given up
/// before the rest of it is there.
async fn body_of(response: &web_sys::Response) -> Result<Vec<u8>, JsValue> {
    let length = response.headers().get("Content-Length")?;
    let length = length.and_then(|n| n.trim().parse::<u64>().ok());
    let Some(stream) = response.body() else {
        return Ok(Vec::new());
    };
    if length.is_some_and(|n| n > MOST_ANSWER) {
        let _ = JsFuture::from(stream.cancel()).await;
        return Err(JsValue::from_str(TOO_LONG));
    }
    let reader: web_sys::ReadableStreamDefaultReader = stream.get_reader().dyn_into()?;
    let mut body = Vec::new();
    loop {
        let piece = JsFuture::from(reader.read()).await?;
        if js_sys::Reflect::get(&piece, &"done".into())?.is_truthy() {
            return Ok(body);
        }
        let piece = js_sys::Reflect::get(&piece, &"value".into())?;
        let piece: js_sys::Uint8Array = piece.dyn_into()?;
        if body.len() as u64 + u64::from(piece.length()) > MOST_ANSWER {
            let _ = JsFuture::from(reader.cancel()).await;
            return Err(JsValue::from_str(TOO_LONG));
        }
        body.extend(piece.to_vec());
    }
}

async fn fetch(request: Request) -> Result<Answer, JsValue> {
    if !may_ask(&request.url) {
        return Err(JsValue::from_str(NOT_ENCRYPTED));
    }
    let heads = Headers::new()?;
    heads.set("Accept", "application/json")?;
    if let Some(etag) = &request.etag {
        heads.set("If-None-Match", etag)?;
    }
    if let Some(sign_in) = &request.sign_in {
        heads.set("Authorization", &sign_in.header())?;
    }
    let init = RequestInit::new();
    init.set_method(match request.method {
        Method::Get => "GET",
        Method::Post => "POST",
        Method::Delete => "DELETE",
    });
    init.set_mode(RequestMode::Cors);
    init.set_credentials(RequestCredentials::Omit);
    // A sign-in never goes to another address.
    init.set_redirect(web_sys::RequestRedirect::Error);
    init.set_signal(Some(&AbortSignal::timeout_with_u32(PATIENCE)));
    if let Some(body) = &request.body {
        heads.set("Content-Type", &body.media)?;
        init.set_body(&js_sys::Uint8Array::from(body.bytes.as_slice()).into());
    }
    init.set_headers(&heads.into());
    let window = web_sys::window().ok_or(JsValue::NULL)?;
    let response = JsFuture::from(window.fetch_with_str_and_init(&request.url, &init)).await?;
    let response: web_sys::Response = response.dyn_into()?;
    let body = body_of(&response).await?;
    let wait = response.headers().get("Retry-After")?;
    Ok(Answer {
        status: response.status(),
        retry_after: crate::wait(wait),
        etag: response.headers().get("ETag")?,
        media: response.headers().get("Content-Type")?,
        body,
    })
}
