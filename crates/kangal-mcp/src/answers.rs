// SPDX-License-Identifier: AGPL-3.0-or-later
//! No answer is longer than a client can read at once
//! (docs/design/mcp.md, "Long answers"). What is longer is cut where it is
//! long: a list keeps its first rows, a text its beginning, and the answer
//! says at which places how many there are and how to read on. The whole
//! answer is kept for `read_more`, so the parts fit together although the
//! document changes in between, and nothing has to run twice.

use crate::tools::Reply;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;

/// So many characters an answer has at most (as bytes of its text).
pub const LIMIT: usize = 20_000;
/// The least one may ask for: below it no row of a list may fit.
const LEAST: usize = 4_000;
/// So many whole answers are kept of one client,
const KEPT: usize = 16;
/// and so many bytes of all together; the last one always.
const KEPT_BYTES: usize = 64 << 20;
/// A row that stands first and does not fit is cut itself when there is
/// this much room for it; with less the list stays empty.
const ROOM_FOR_A_ROW: usize = 1_000;

/// The tool that reads on.
pub(crate) const READ_MORE: &str = "read_more";

struct Kept {
    id: String,
    client: String,
    bytes: usize,
    whole: Value,
}

/// The long answers given last.
pub struct Answers {
    /// `None`: every answer is given whole.
    limit: Option<usize>,
    kept: VecDeque<Kept>,
    made: u64,
}

impl Default for Answers {
    fn default() -> Self {
        Answers {
            limit: Some(LIMIT),
            kept: VecDeque::new(),
            made: 0,
        }
    }
}

/// A place where something was left out.
#[derive(Debug, PartialEq)]
struct Cut {
    /// JSON pointer into the whole answer.
    at: String,
    /// The first that is left out.
    from: usize,
    /// How many there are.
    of: usize,
}

impl Answers {
    /// Answers have at most `limit` characters; 0 gives them whole, for a
    /// script that reads every one.
    pub fn limit_to(&mut self, limit: usize) {
        self.limit = (limit > 0).then(|| limit.max(LEAST));
    }

    /// `reply` as `client` gets it: itself when it is short enough, else cut,
    /// the whole kept. Of plain text the second value says how to read on.
    pub(crate) fn fit(
        &mut self,
        client: &str,
        text_only: bool,
        reply: &mut Reply,
    ) -> Option<String> {
        let limit = self.limit.filter(|l| reply.text.len() > *l)?;
        let parsed = serde_json::from_str::<Value>(&reply.text).ok();
        let list = parsed.filter(|v| !text_only && (v.is_object() || v.is_array()));
        let bytes = reply.text.len();
        match list {
            Some(whole) => {
                let id = self.next_id();
                reply.text = fitted(limit, &id, |room, cuts| {
                    match cut(&whole, room, "", 0, cuts) {
                        Value::Object(part) => part,
                        rows => Map::from_iter([("rows".to_owned(), rows)]),
                    }
                });
                self.keep(id, client, bytes, whole);
                None
            }
            None => {
                let id = self.next_id();
                let whole = Value::String(std::mem::take(&mut reply.text));
                let mut cuts = Vec::new();
                if let Value::String(part) = cut(&whole, limit, "", 0, &mut cuts) {
                    reply.text = part;
                }
                let note = cuts.first().map(|c| {
                    let args = json!({"answer": id, "from": c.from});
                    format!(
                        "Cut: these are the first {} of {} characters. {READ_MORE} {args} reads on.",
                        c.from, c.of
                    )
                });
                self.keep(id, client, bytes, whole);
                note
            }
        }
    }

    fn next_id(&mut self) -> String {
        self.made += 1;
        format!("a{}", self.made)
    }

    fn keep(&mut self, id: String, client: &str, bytes: usize, whole: Value) {
        self.kept.push_back(Kept {
            id,
            client: client.to_owned(),
            bytes,
            whole,
        });
        // One client's answers do not push those of another out.
        let own = |k: &Kept| k.client == client;
        if self.kept.iter().filter(|k| own(k)).count() > KEPT {
            let oldest = self.kept.iter().position(own);
            oldest.and_then(|at| self.kept.remove(at));
        }
        let bytes = |kept: &VecDeque<Kept>| kept.iter().map(|k| k.bytes).sum::<usize>();
        while self.kept.len() > 1 && bytes(&self.kept) > KEPT_BYTES {
            self.kept.pop_front();
        }
    }

    /// The part of the kept answer `id` at `at`, from its row, entry or
    /// character `from` on.
    pub(crate) fn read(
        &self,
        client: &str,
        id: &str,
        at: &str,
        from: usize,
        characters: Option<usize>,
    ) -> Result<String, String> {
        let mine = |k: &&Kept| k.id == id && k.client == client;
        let kept = self.kept.iter().find(mine).ok_or_else(|| {
            format!("the answer '{id}' is not kept any more: call the tool it came from again")
        })?;
        let place = kept.whole.pointer(at);
        let place =
            place.ok_or_else(|| format!("there is nothing at '{at}' in the answer {id}"))?;
        let of = length(place);
        if from > 0 && from >= of {
            return Err(format!(
                "'{at}' in the answer {id} has {of}: nothing from {from} on"
            ));
        }
        let limit = characters.or(self.limit).unwrap_or(usize::MAX).max(LEAST);
        Ok(fitted(limit, id, |room, cuts| {
            let part = cut(place, room, at, from, cuts);
            let head = json!({"answer": id, "at": at, "from": from, "of": of, "part": part});
            match head {
                Value::Object(head) => head,
                _ => Map::new(),
            }
        }))
    }
}

/// The text of what `make` makes for the room it is given, with the places
/// it has cut, in at most `limit` characters.
fn fitted(
    limit: usize,
    id: &str,
    make: impl Fn(usize, &mut Vec<Cut>) -> Map<String, Value>,
) -> String {
    let mut room = limit - limit.min(LEAST) / 8;
    let mut text = String::new();
    // What is said of the places takes room too: known when they are.
    for _ in 0..4 {
        let mut cuts = Vec::new();
        let mut part = make(room, &mut cuts);
        if !cuts.is_empty() {
            part.insert("left_out".to_owned(), told(id, &cuts));
        }
        text = Value::Object(part).to_string();
        if text.len() <= limit {
            break;
        }
        room = room.saturating_sub(text.len() - limit + 100);
    }
    text
}

fn told(id: &str, cuts: &[Cut]) -> Value {
    let row = |c: &Cut| json!({"at": c.at, "from": c.from, "of": c.of});
    json!({
        "answer": id,
        "places": cuts.iter().map(row).collect::<Vec<_>>(),
        "read_on": format!("{READ_MORE} with 'answer' and 'at' and 'from' of a place"),
    })
}

/// How many rows, entries or characters `v` has.
fn length(v: &Value) -> usize {
    match v {
        Value::Array(rows) => rows.len(),
        Value::Object(map) => map.len(),
        Value::String(s) => s.chars().count(),
        _ => 1,
    }
}

fn size(v: &Value) -> usize {
    v.to_string().len()
}

/// What the name of an entry takes, with its quotes and signs.
fn entry(key: &str) -> usize {
    key.chars().map(written).sum::<usize>() + 4
}

/// What the names in `map` take, each with a short value.
fn names(map: &Map<String, Value>) -> usize {
    map.keys().map(|key| entry(key) + 30).sum()
}

/// `v` from its part `from` on in about `room` characters; what is left out
/// is told in `cuts`.
fn cut(v: &Value, room: usize, at: &str, from: usize, cuts: &mut Vec<Cut>) -> Value {
    if from == 0 && size(v) <= room {
        return v.clone();
    }
    match v {
        Value::Array(rows) => {
            let of_rows = rows.iter().enumerate().skip(from);
            let part = first(
                of_rows,
                |_, r| size(r) + 1,
                |i, r, room, cuts| cut(r, room, &format!("{at}/{i}"), 0, cuts),
                room,
                cuts,
            );
            told_to(at, from + part.len(), rows.len(), cuts);
            Value::Array(part)
        }
        // So many entries that not even their names have room: like rows.
        Value::Object(map) if from > 0 || names(map) > room => {
            let entries = map.iter().skip(from);
            let part = first(
                entries,
                |key, v| size(v) + entry(key),
                |key, v, room, cuts| {
                    let room = room.saturating_sub(entry(key));
                    cut(v, room, &under(at, key), 0, cuts)
                },
                room,
                cuts,
            );
            let shown = from + part.len();
            told_to(at, shown, map.len(), cuts);
            let keys = map.keys().skip(from).cloned();
            Value::Object(keys.zip(part).collect())
        }
        Value::Object(map) => {
            let share = share(map, room);
            let entry = |(key, v): (&String, &Value)| {
                let room = share.saturating_sub(key.len() + 4);
                (key.clone(), cut(v, room, &under(at, key), 0, cuts))
            };
            Value::Object(map.iter().map(entry).collect())
        }
        Value::String(s) => {
            let mut left = room.saturating_sub(2);
            let fits = |c: &char| {
                let long = written(*c);
                let fits = long <= left;
                left = left.saturating_sub(long);
                fits
            };
            let part: String = s.chars().skip(from).take_while(fits).collect();
            let of = s.chars().count();
            told_to(at, from + part.chars().count(), of, cuts);
            Value::String(part)
        }
        _ => v.clone(),
    }
}

fn told_to(at: &str, from: usize, of: usize, cuts: &mut Vec<Cut>) {
    if from < of {
        let at = at.to_owned();
        cuts.push(Cut { at, from, of });
    }
}

/// The first of `rows` that have room. When not even the first one has, it
/// is cut itself, so that one always comes on.
fn first<'a, K>(
    rows: impl Iterator<Item = (K, &'a Value)>,
    size: impl Fn(&K, &Value) -> usize,
    cut: impl Fn(K, &Value, usize, &mut Vec<Cut>) -> Value,
    room: usize,
    cuts: &mut Vec<Cut>,
) -> Vec<Value> {
    let mut left = room.saturating_sub(2);
    let mut out = Vec::new();
    for (key, row) in rows {
        let long = size(&key, row);
        if long <= left {
            left -= long;
            out.push(row.clone());
            continue;
        }
        if out.is_empty() && left >= ROOM_FOR_A_ROW {
            out.push(cut(key, row, left, cuts));
        }
        break;
    }
    out
}

/// What each entry of `map` may take: the short ones what they need, the
/// long ones the same part of the rest.
fn share(map: &Map<String, Value>, room: usize) -> usize {
    let mut sizes: Vec<usize> = map.iter().map(|(k, v)| k.len() + 4 + size(v)).collect();
    sizes.sort_unstable();
    let (mut left, count) = (room.saturating_sub(2), sizes.len());
    for (i, size) in sizes.iter().enumerate() {
        let fair = left / (count - i);
        if *size > fair {
            return fair;
        }
        left -= size;
    }
    usize::MAX
}

/// The JSON pointer of `key` under `at`.
fn under(at: &str, key: &str) -> String {
    format!("{at}/{}", key.replace('~', "~0").replace('/', "~1"))
}

/// How many bytes JSON writes for `c`.
fn written(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long() -> Value {
        let face = |i: usize| json!({"name": format!("Face.{i}"), "centre": [i, 0, 1.5]});
        json!({
            "prompt": "Select",
            "tree": (0..900).map(|i| json!({"id": i, "name": format!("Pad.{i}")})).collect::<Vec<_>>(),
            "solids": [{"volume": 2, "faces": (0..3000).map(face).collect::<Vec<_>>()}],
            "note": "a \"text\"\n".repeat(9000),
        })
    }

    /// The whole of the place `at`, read part by part.
    fn read_all(a: &Answers, at: &str) -> Value {
        let (mut rows, mut text, mut from) = (Vec::new(), String::new(), 0);
        loop {
            let page = a.read("one", "a1", at, from, None).unwrap();
            assert!(page.len() <= LIMIT, "{}", page.len());
            let page: Value = serde_json::from_str(&page).unwrap();
            match &page["part"] {
                Value::Array(part) => rows.extend(part.clone()),
                part => text += part.as_str().unwrap(),
            }
            let places = page["left_out"]["places"].as_array();
            match places.into_iter().flatten().find(|p| p["at"] == at) {
                Some(next) => from = next["from"].as_u64().unwrap() as usize,
                None if rows.is_empty() => return json!(text),
                None => return json!(rows),
            }
        }
    }

    #[test]
    fn a_long_answer_is_cut_where_it_is_long_and_read_on() {
        let mut a = Answers::default();
        let whole = long();
        let mut reply = Reply::ok(whole.to_string());
        assert_eq!(a.fit("one", false, &mut reply), None);
        assert!(reply.text.len() <= LIMIT && reply.text.len() > LIMIT / 2);
        let v: Value = serde_json::from_str(&reply.text).unwrap();
        assert_eq!(v["prompt"], "Select");
        assert_eq!(v["solids"][0]["volume"], 2);
        let places = v["left_out"]["places"].as_array().unwrap();
        for at in ["/tree", "/solids/0/faces", "/note"] {
            let place = places.iter().find(|p| p["at"] == at).expect(at);
            assert_eq!(place["of"], length(whole.pointer(at).unwrap()));
            assert_eq!(place["from"], length(v.pointer(at).unwrap()));
            assert_eq!(&read_all(&a, at), whole.pointer(at).unwrap());
        }
        // More at once for a script, and nothing for another client.
        let all = a.read("one", "a1", "", 0, Some(10_000_000)).unwrap();
        let all: Value = serde_json::from_str(&all).unwrap();
        assert_eq!(all["part"], whole);
        assert!(a.read("two", "a1", "", 0, None).is_err());
        assert!(a.read("one", "a1", "/nothing", 0, None).is_err());
        assert!(a.read("one", "a1", "/tree", 900, None).is_err());
    }

    #[test]
    fn a_text_is_cut_and_its_parts_make_the_whole() {
        let mut a = Answers::default();
        let whole = "\u{e7}a \"b\"\n".repeat(20_000);
        let mut reply = Reply::ok(whole.clone());
        let note = a.fit("one", true, &mut reply).unwrap();
        assert!(note.contains(r#""answer":"a1""#), "{note}");
        assert!(reply.text.len() <= LIMIT && whole.starts_with(&reply.text));
        assert_eq!(read_all(&a, ""), json!(whole));
    }

    #[test]
    fn many_entries_are_read_like_rows() {
        let map = |n: usize| (0..n).map(|i| (format!("key{i}"), json!(i))).collect();
        let whole = Value::Object(map(5000));
        let mut a = Answers::default();
        let mut reply = Reply::ok(whole.to_string());
        a.fit("one", false, &mut reply);
        assert!(reply.text.len() <= LIMIT);
        let v: Value = serde_json::from_str(&reply.text).unwrap();
        let place = &v["left_out"]["places"][0];
        assert_eq!(place["of"], 5000);
        let from = place["from"].as_u64().unwrap() as usize;
        let page = a.read("one", "a1", "", from, None).unwrap();
        let page: Value = serde_json::from_str(&page).unwrap();
        let next = whole.as_object().unwrap().keys().nth(from).unwrap();
        assert!(page["part"].get(next).is_some());
    }

    /// Names as long as the paths of files take their room too: every page has
    /// something, and the pages make the whole.
    #[test]
    fn entries_with_long_names_come_on() {
        let key = |i: usize| format!("{}/{i}", "folder \"a\"".repeat(40));
        let value = |i: usize| json!({"size": i, "text": "x".repeat(2000)});
        let whole: Map<String, Value> = (0..200).map(|i| (key(i), value(i))).collect();
        let mut a = Answers::default();
        a.limit_to(LEAST);
        a.fit("one", false, &mut Reply::ok(json!(whole).to_string()));
        let (mut from, mut pages) = (0, 0);
        while from < whole.len() {
            let page = a.read("one", "a1", "", from, None).unwrap();
            assert!(page.len() <= LEAST, "{}", page.len());
            let page: Value = serde_json::from_str(&page).unwrap();
            let part = page["part"].as_object().unwrap();
            assert!(!part.is_empty(), "it stands still at {from}");
            from += part.len();
            pages += 1;
        }
        assert!(pages > 50);
    }

    #[test]
    fn a_short_answer_stays_and_old_ones_go() {
        let mut a = Answers::default();
        let mut short = Reply::ok("{}".into());
        assert_eq!(a.fit("one", false, &mut short), None);
        assert_eq!((short.text.as_str(), a.kept.len()), ("{}", 0));
        for _ in 0..KEPT + 3 {
            a.fit("one", true, &mut Reply::ok("x".repeat(LIMIT + 1)));
        }
        assert_eq!(a.kept.len(), KEPT);
        a.fit("two", true, &mut Reply::ok("x".repeat(LIMIT + 1)));
        assert_eq!(a.kept.len(), KEPT + 1, "another client's stay");
        assert!(a.read("one", "a1", "", 0, None).is_err());
        a.limit_to(0);
        let mut whole = Reply::ok("x".repeat(LIMIT + 1));
        a.fit("one", true, &mut whole);
        assert_eq!(whole.text.len(), LIMIT + 1);
    }
}
