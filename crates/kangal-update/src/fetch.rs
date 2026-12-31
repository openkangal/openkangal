// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fetching a file with true progress. Every step to another address is decided
//! here, so that no link follows one by itself.

use crate::{address, Why};
use std::io::Read;

/// What one address answered.
pub struct Answer {
    pub status: u16,
    /// The head `Location`.
    pub location: Option<String>,
    pub body: Box<dyn Read>,
}

/// Asks one address, once: it follows nothing and sends nothing about the person.
pub trait Net: Send {
    fn ask(&self, url: &str) -> Option<Answer>;
}

/// How often a package may be sent on.
pub const HOPS: usize = 3;

/// The file at `url`, at most `most` bytes. `told` hears how many have come and
/// says whether to go on. `hops`: so often it may be sent on.
pub fn get(
    net: &dyn Net,
    url: &str,
    most: u64,
    hops: usize,
    told: &mut dyn FnMut(u64) -> bool,
) -> Result<Vec<u8>, Why> {
    let mut url = url.to_owned();
    let mut left = hops;
    let mut body = loop {
        if !told(0) {
            return Err(Why::Stopped);
        }
        let answer = net.ask(&url).ok_or(Why::Unreached)?;
        match (answer.status, answer.location) {
            (200, _) => break answer.body,
            (301 | 302 | 303 | 307 | 308, Some(to)) if left > 0 => {
                if !address::may_follow(&to) {
                    log::warn!("an update was sent on to an address that is not allowed");
                    return Err(Why::Address);
                }
                left -= 1;
                url = to;
            }
            (status, _) => {
                log::info!("an update was answered with {status}");
                return Err(Why::Unreached);
            }
        }
    };
    let mut out = Vec::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        let read = match body.read(&mut piece) {
            Ok(0) => return Ok(out),
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                log::info!("an update broke off: {e}");
                return Err(Why::Unreached);
            }
        };
        if (out.len() + read) as u64 > most {
            return Err(Why::Damaged);
        }
        out.extend_from_slice(&piece[..read]);
        if !told(out.len() as u64) {
            return Err(Why::Stopped);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Addresses with what they answer: a file, or where they send to.
    #[derive(Clone, Default)]
    pub(crate) struct Shelf(pub BTreeMap<String, Result<Vec<u8>, String>>);

    impl Net for Shelf {
        fn ask(&self, url: &str) -> Option<Answer> {
            Some(match self.0.get(url)? {
                Ok(file) => Answer {
                    status: 200,
                    location: None,
                    body: Box::new(std::io::Cursor::new(file.clone())),
                },
                Err(to) => Answer {
                    status: 302,
                    location: Some(to.clone()),
                    body: Box::new(std::io::empty()),
                },
            })
        }
    }

    const ON: &str = "https://objects.githubusercontent.com/";

    fn shelf() -> Shelf {
        let mut own = Shelf::default();
        own.0.insert("a".into(), Err(format!("{ON}1")));
        own.0.insert(format!("{ON}1"), Err(format!("{ON}2")));
        own.0.insert(format!("{ON}2"), Ok(vec![7; 200_000]));
        own.0
            .insert("b".into(), Err("https://example.org/x".into()));
        own.0.insert("https://example.org/x".into(), Ok(vec![1]));
        own
    }

    fn quiet(url: &str, most: u64, hops: usize) -> Result<usize, Why> {
        get(&shelf(), url, most, hops, &mut |_| true).map(|f| f.len())
    }

    #[test]
    fn it_is_sent_on_only_where_that_is_allowed() {
        assert_eq!(quiet("a", 200_000, HOPS), Ok(200_000));
        assert_eq!(quiet("a", 200_000, 1), Err(Why::Unreached));
        assert_eq!(quiet("b", 200_000, HOPS), Err(Why::Address));
        assert_eq!(quiet("c", 200_000, HOPS), Err(Why::Unreached));
        assert_eq!(quiet("a", 199_999, HOPS), Err(Why::Damaged));
    }

    #[test]
    fn progress_is_what_has_come_and_it_can_be_stopped() {
        let mut heard = Vec::new();
        let all = get(&shelf(), "a", 200_000, HOPS, &mut |n| {
            heard.push(n);
            true
        });
        assert!(all.is_ok() && heard.is_sorted() && heard.last() == Some(&200_000));
        let half = get(&shelf(), "a", 200_000, HOPS, &mut |n| n < 100_000);
        assert_eq!(half, Err(Why::Stopped));
    }
}
