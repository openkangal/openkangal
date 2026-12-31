// SPDX-License-Identifier: AGPL-3.0-or-later
//! The folder of kept geometry: what is found, and what is dropped.

use super::*;
use std::time::Duration;

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        let name = format!("kangal-geometry-{}", kangal_core::platform::new_uuid());
        Temp(std::env::temp_dir().join(name))
    }

    /// Makes the file look used `seconds` ago.
    fn age(&self, name: &str, seconds: u64) {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(self.0.join(format!("{name}.kgeom")))
            .unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(seconds))
            .unwrap();
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const ROOM: u64 = 1000;

#[test]
fn a_state_is_found_and_else_the_newest_of_its_document() {
    let temp = Temp::new();
    let store = FileGeometryStore::new(temp.0.clone());
    assert_eq!(store.read("a1", "1", ROOM), None, "no folder yet");
    store.write("a1", "1", b"first", ROOM).unwrap();
    temp.age("a1-1", 60);
    store.write("a1", "2", b"second", ROOM).unwrap();
    store.write("b2", "9", b"other", ROOM).unwrap();
    assert_eq!(store.read("a1", "1", ROOM).unwrap(), b"first");
    temp.age("a1-1", 60);
    assert_eq!(store.read("a1", "7", ROOM).unwrap(), b"second");
    assert_eq!(
        store.read("c3", "1", ROOM),
        None,
        "never of another document"
    );
    store.remove("a1");
    assert_eq!(store.read("a1", "1", ROOM), None);
    assert_eq!(store.read("b2", "9", ROOM).unwrap(), b"other");
    std::fs::write(temp.0.join("notes.txt"), "the user's").unwrap();
    store.clear();
    assert_eq!(store.read("b2", "9", ROOM), None);
    assert!(temp.0.join("notes.txt").is_file(), "only its own files go");
}

/// A file grown beyond what is ever written is not taken into memory.
#[test]
fn a_file_too_large_is_not_read() {
    let temp = Temp::new();
    let store = FileGeometryStore::new(temp.0.clone());
    store.write("a1", "1", &[7; 100], ROOM).unwrap();
    assert_eq!(store.read("a1", "1", 100).unwrap(), [7; 100]);
    assert_eq!(store.read("a1", "1", 99), None);
    assert_eq!(store.read("a1", "2", 99), None, "nor as the newest");
}

#[test]
fn old_states_go_and_the_folder_stays_within_its_room() {
    let temp = Temp::new();
    let store = FileGeometryStore::new(temp.0.clone());
    for k in 0..5 {
        store.write("a1", &k.to_string(), &[0; 100], ROOM).unwrap();
        temp.age(&format!("a1-{k}"), 100 - k);
    }
    store.write("a1", "5", &[0; 100], ROOM).unwrap();
    assert_eq!(store.files("a1").len(), STATES);
    store.write("b2", "0", &[0; 600], ROOM).unwrap();
    assert_eq!(store.files("").len(), 4, "900 bytes fit");
    // The oldest of all goes first, whichever document it is of.
    temp.age("b2-0", 1);
    store.write("c3", "0", &[0; 350], ROOM).unwrap();
    let left: u64 = store.files("").iter().map(|f| f.size).sum();
    assert!(left <= ROOM, "{left}");
    assert_eq!(store.read("c3", "0", ROOM).unwrap().len(), 350);
    assert!(store.files("a1").len() < STATES);
}

/// In a folder that is there, whether or not a part lies in it.
#[test]
fn results_of_a_vault_go_into_a_folder_that_is_there() {
    let temp = Temp::new();
    std::fs::create_dir_all(&temp.0).unwrap();
    let store = FileGeometryStore::new(temp.0.join("cache"));
    let at = |name: &str| temp.0.join(name).to_string_lossy().into_owned();
    store.write_at(&at("cd.kgeom"), b"shape").unwrap();
    let back = store.read_beside(&at("cd.kgeom"), ROOM);
    assert_eq!(back.unwrap(), b"shape");
    store.write_at(&at("away/cd.kgeom"), b"shape").unwrap();
    store.write_at(&at("cd.json"), b"shape").unwrap();
    assert!(!temp.0.join("away").exists() && !temp.0.join("cd.json").exists());
}

/// A server that keeps to a folder reads and writes no results outside of it,
/// whatever document it is told of.
#[test]
fn a_store_with_a_root_stays_in_it() {
    let temp = Temp::new();
    for folder in ["root/sub", "outside"] {
        std::fs::create_dir_all(temp.0.join(folder)).unwrap();
        let part = temp.0.join(folder).join("Blade.kpart");
        std::fs::write(part, "{}").unwrap();
    }
    let mut store = FileGeometryStore::new(temp.0.join("cache"));
    let at = |path: &str| temp.0.join(path).to_string_lossy().into_owned();
    let secret = at("outside/Blade.kgeom");
    std::fs::write(&secret, b"theirs").unwrap();
    assert!(store.read_beside(&secret, ROOM).is_some(), "without a root");
    store.root = Some(temp.0.join("root").canonicalize().unwrap());
    let own = at("root/sub/Blade.kgeom");
    store.write_beside(&own, b"shape").unwrap();
    assert_eq!(store.read_beside(&own, ROOM).unwrap(), b"shape");
    for way in [secret.clone(), at("root/../outside/Blade.kgeom")] {
        assert_eq!(store.read_beside(&way, ROOM), None, "{way}");
        store.write_beside(&way, b"ours").unwrap();
        store.write_at(&way, b"ours").unwrap();
    }
    assert_eq!(std::fs::read(&secret).unwrap(), b"theirs");
    // A link beside a part to a file elsewhere is no result of it.
    #[cfg(unix)]
    {
        let link = at("root/Pin.kgeom");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        assert_eq!(store.read_beside(&link, ROOM), None);
        store.root = None;
        assert_eq!(store.read_beside(&link, ROOM), None);
    }
}

#[test]
fn what_is_no_file_is_not_opened() {
    let temp = Temp::new();
    std::fs::create_dir_all(temp.0.join("Blade.kgeom")).unwrap();
    std::fs::create_dir_all(temp.0.join("a1-1.kgeom")).unwrap();
    let store = FileGeometryStore::new(temp.0.clone());
    let at = temp.0.join("Blade.kgeom").to_string_lossy().into_owned();
    assert_eq!(store.read_beside(&at, ROOM), None);
    assert_eq!(store.read("a1", "1", ROOM), None);
}

/// Beside a part that is stored, and nowhere else.
#[test]
fn results_lie_beside_a_stored_part_only() {
    let temp = Temp::new();
    std::fs::create_dir_all(&temp.0).unwrap();
    let store = FileGeometryStore::new(temp.0.join("cache"));
    let at = temp.0.join("Blade.kgeom").to_string_lossy().into_owned();
    store.write_beside(&at, b"shape").unwrap();
    assert_eq!(store.read_beside(&at, ROOM), None, "there is no such part");
    std::fs::write(temp.0.join("Blade.kpart"), "{}").unwrap();
    store.write_beside(&at, b"shape").unwrap();
    assert_eq!(store.read_beside(&at, ROOM).unwrap(), b"shape");
    assert_eq!(store.read_beside(&at, 4), None, "too large");
    // The folder of the program is another thing.
    store.clear();
    assert!(store.read_beside(&at, ROOM).is_some());
    for odd in ["Blade.kgeom", "", &at.replace(".kgeom", ".kpart")] {
        store.write_beside(odd, b"x").unwrap();
        assert_eq!(store.read_beside(odd, ROOM), None, "{odd}");
    }
    assert_eq!(
        std::fs::read(temp.0.join("Blade.kpart")).unwrap(),
        b"{}",
        "the part is not touched"
    );
}

/// Documents named from the folder of the server: by its root where it has
/// one. A name a client gave a text leads nowhere.
#[test]
fn a_part_named_from_the_folder_has_its_results_beside_it() {
    let temp = Temp::new();
    std::fs::create_dir_all(temp.0.join("parts")).unwrap();
    std::fs::write(temp.0.join("parts/Ring.kpart"), "{}").unwrap();
    let mut store = FileGeometryStore::new(temp.0.join("cache"));
    store.root = Some(temp.0.canonicalize().unwrap());
    store.write_beside("parts/Ring.kgeom", b"shape").unwrap();
    assert!(temp.0.join("parts/Ring.kgeom").is_file());
    let back = store.read_beside("parts/Ring.kgeom", ROOM);
    assert_eq!(back.unwrap(), b"shape");
    store.write_beside("parts/Pin.kgeom", b"shape").unwrap();
    store.write_beside("../Ring.kgeom", b"shape").unwrap();
    assert!(!temp.0.join("parts/Pin.kgeom").exists());
    assert_eq!(store.read_beside("parts/Pin.kgeom", ROOM), None);
}
