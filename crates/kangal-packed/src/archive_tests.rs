// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn package(names: &[&str]) -> Vec<u8> {
    let of = |n: &&str| ((*n).to_owned(), n.repeat(40).into_bytes());
    write(&names.iter().map(of).collect::<Vec<_>>()).unwrap()
}

#[test]
fn what_is_packed_comes_out_as_it_was() {
    let small = ("a.txt".to_owned(), b"x".to_vec());
    let large = ("resources/b.json".to_owned(), b"0123456789".repeat(5000));
    let bytes = write(&[small.clone(), large.clone()]).unwrap();
    assert!(bytes.len() < 5000, "deflated: {}", bytes.len());
    assert_eq!(bytes, write(&[small.clone(), large.clone()]).unwrap());
    let own = Archive::read(bytes).unwrap();
    for (name, content) in [small, large] {
        assert_eq!(own.content(&name, MOST).unwrap(), content);
    }
    assert!(own.content("c", MOST).is_err());
}

#[test]
fn names_that_lead_elsewhere_are_refused() {
    let odd = [
        "../a.dll",
        "/etc/x",
        "C:/x",
        "a\\b",
        "resources/../../x",
        "",
        "a//b",
        "./a",
        "a./b",
        "a /b",
        "resources/nul.txt",
        "Com1",
        "x/LPT9 .json",
        "resources/CON/x",
    ];
    for name in odd {
        assert!(!is_safe(name), "{name}");
    }
    for name in [
        "resources/a.txt",
        "resources/",
        "console.txt",
        "com10.x",
        "null",
    ] {
        assert!(is_safe(name), "{name}");
    }
    // Also in a file that was made so: the name is put into its bytes.
    let mut bytes = package(&["xx/a.dll"]);
    while let Some(at) = bytes.windows(3).position(|w| w == b"xx/") {
        bytes[at..at + 3].copy_from_slice(b"../");
    }
    let why = Archive::read(bytes).err().unwrap().to_string();
    assert!(why.contains("../a.dll"), "{why}");
}

#[test]
fn a_damaged_file_and_what_is_no_package_are_told() {
    let whole = package(&["resources/a.txt"]);
    for n in 0..whole.len() {
        // Cut anywhere it is an error, never a panic.
        assert!(Archive::read(whole[..n].to_vec()).is_err(), "{n}");
    }
    let mut other = whole.clone();
    let at = 30 + "resources/a.txt".len() + 2;
    other[at] ^= 0x55;
    let read = Archive::read(other).unwrap();
    assert!(read.content("resources/a.txt", MOST).is_err());
    assert!(Archive::read(b"no zip at all, but longer than its end".to_vec()).is_err());
}

#[test]
fn two_names_that_are_one_on_some_systems_are_refused() {
    let why = Archive::read(package(&["a.txt", "A.TXT"])).err().unwrap();
    assert!(why.to_string().contains("two files"), "{why}");
}

/// A size it does not have: refused before it fills the memory.
#[test]
fn a_file_that_swells_is_refused() {
    let mut bytes = package(&["a.txt"]);
    let list = bytes.len() - END_SIZE - 46 - 5;
    assert_eq!(u32_at(&bytes, list), Ok(CENTRAL));
    bytes[list + 24..list + 28].copy_from_slice(&(1u32 << 30).to_le_bytes());
    let why = Archive::read(bytes).err().unwrap().to_string();
    assert!(why.contains("bytes"), "{why}");
}

/// Two entries of the list that give out the same bytes, as many could.
#[test]
fn files_that_share_their_bytes_are_refused() {
    let mut bytes = package(&["a.txt", "b.txt"]);
    let second = bytes.len() - END_SIZE - 46 - 5;
    assert_eq!(u32_at(&bytes, second), Ok(CENTRAL));
    bytes[second + 42..second + 46].copy_from_slice(&0u32.to_le_bytes());
    let why = Archive::read(bytes).err().unwrap().to_string();
    assert!(why.contains("the same place"), "{why}");
}

#[test]
fn a_file_larger_than_was_asked_for_is_not_unpacked() {
    let own = Archive::read(package(&["a.txt"])).unwrap();
    assert_eq!(own.content("a.txt", 200).unwrap().len(), 200);
    let why = own.content("a.txt", 199).unwrap_err().to_string();
    assert!(why.contains("200 bytes"), "{why}");
}

/// Its contents go on longer than the list says: they are cut and refused.
#[test]
fn contents_longer_than_told_are_refused() {
    let mut bytes = package(&["a.txt"]);
    let list = bytes.len() - END_SIZE - 46 - 5;
    bytes[list + 24..list + 28].copy_from_slice(&100u32.to_le_bytes());
    let own = Archive::read(bytes).unwrap();
    let why = own.content("a.txt", MOST).unwrap_err().to_string();
    assert!(why.contains("damaged"), "{why}");
}
