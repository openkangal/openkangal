// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cuts what a worker writes to its standard error into log lines of a
//! limited length. See `docs/design/simulation-jobs.md`.

use crate::snapshot::LINE_BYTES;

#[derive(Debug, Default)]
pub struct LineCutter {
    /// The line that has no end yet.
    open: Vec<u8>,
}

impl LineCutter {
    /// Adds bytes and gives each line that is complete to `out`. A line that
    /// grows too long is given in pieces.
    pub fn add(&mut self, bytes: &[u8], out: &mut dyn FnMut(String)) {
        for b in bytes {
            if *b == b'\n' {
                self.end(out);
            } else {
                self.open.push(*b);
                if self.open.len() == LINE_BYTES {
                    self.end(out);
                }
            }
        }
    }

    /// Gives the last line, if it had no end. Empty lines are left out.
    pub fn end(&mut self, out: &mut dyn FnMut(String)) {
        let line = std::mem::take(&mut self.open);
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end();
        if !line.is_empty() {
            out(line.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_cut_at_their_ends_and_at_the_limit() {
        let mut got = Vec::new();
        let mut cut = LineCutter::default();
        cut.add(b"first\r\nsec", &mut |l| got.push(l));
        cut.add(b"ond\n\n\xff", &mut |l| got.push(l));
        cut.end(&mut |l| got.push(l));
        assert_eq!(got, ["first", "second", "\u{fffd}"]);

        got.clear();
        cut.add(&[b'x'; 2 * LINE_BYTES + 1], &mut |l| got.push(l));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].len(), LINE_BYTES);
    }
}
