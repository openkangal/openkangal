// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the messages and their framing (`message.rs`).

use super::*;

fn all() -> Vec<Message> {
    vec![
        Message::Start {
            job: "static".into(),
            input: Payload::Inline(vec![1, 2, 3]),
        },
        Message::Start {
            job: "static".into(),
            input: Payload::File(1 << 33),
        },
        Message::Cancel,
        Message::Hello(BUILD.into()),
        Message::Note(Note::Stage(Stage {
            name: "Mesh".into(),
            index: 0,
            count: 3,
        })),
        Message::Note(Note::Fraction(0.25)),
        Message::Note(Note::Log("20 000 nodes".into())),
        Message::Done(Payload::Inline(Vec::new())),
        Message::Stopped,
        Message::Refused("no restraint".into()),
        Message::Panicked("index".into()),
        Message::Unfit("unknown job".into()),
        Message::Files("disk full".into()),
    ]
}

fn garbage(bytes: &[u8]) -> String {
    match Message::read(&mut &bytes[..]) {
        Err(ReadError::Garbage(what)) => what,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_stream_of_messages_comes_back_in_order() {
    let mut bytes = Vec::new();
    for m in all() {
        m.write(&mut bytes).unwrap();
    }
    let mut from = &bytes[..];
    for m in all() {
        assert_eq!(Message::read(&mut from).unwrap(), Some(m));
    }
    assert_eq!(Message::read(&mut from).unwrap(), None);
}

#[test]
fn a_message_cut_anywhere_is_known_as_cut() {
    let mut bytes = Vec::new();
    all()[0].write(&mut bytes).unwrap();
    for n in 1..bytes.len() {
        assert!(
            matches!(Message::read(&mut &bytes[..n]), Err(ReadError::Cut)),
            "{n} bytes"
        );
    }
}

#[test]
fn foreign_text_another_version_and_a_huge_length_are_refused() {
    assert!(garbage(b"Segmentation fault, core dumped").contains("Segm"));
    assert!(garbage(b"hi\n").contains("hi"));

    let mut frame = Vec::new();
    Message::Cancel.write(&mut frame).unwrap();
    let mut other = frame.clone();
    other[4] = 9;
    assert!(garbage(&other).contains("version 9"));
    let mut other = frame.clone();
    other[6] = 99;
    assert!(garbage(&other).contains("unknown message 99"));
    let mut other = frame.clone();
    other[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(garbage(&other).contains(&u64::MAX.to_string()));
    // A body the message has no use for.
    let mut other = frame;
    other[8] = 1;
    other.push(0);
    assert!(garbage(&other).contains("left over"));
}

#[test]
fn the_largest_inline_payload_fits_and_a_larger_one_is_not_written() {
    let mut bytes = Vec::new();
    let m = Message::Done(Payload::Inline(vec![7; INLINE_BYTES]));
    m.write(&mut bytes).unwrap();
    assert_eq!(Message::read(&mut &bytes[..]).unwrap(), Some(m));
    let mut none = Vec::new();
    let m = Message::Done(Payload::Inline(vec![7; BODY_BYTES]));
    assert!(m.write(&mut none).is_err());
    assert!(none.is_empty());
}
