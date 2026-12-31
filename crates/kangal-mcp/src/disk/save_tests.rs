// SPDX-License-Identifier: AGPL-3.0-or-later
//! A save keeps the old file and its copies until the new one is there.

use super::super::tests::Temp;
use super::*;

#[test]
fn several_earlier_versions_are_kept_and_the_oldest_goes() {
    let temp = Temp::new("generations");
    let path = temp.0.join("part.kpart");
    for text in ["1", "2", "3", "4", "5"] {
        save_file(&path, text.as_bytes(), 3).unwrap();
    }
    let copy = |n| std::fs::read_to_string(older_backup(&path, n)).ok();
    assert_eq!(copy(1).as_deref(), Some("4"));
    assert_eq!(copy(2).as_deref(), Some("3"));
    assert_eq!(copy(3).as_deref(), Some("2"));
    assert_eq!(copy(4), None);
}

#[test]
fn saving_over_a_file_keeps_the_old_content_as_bak() {
    let temp = Temp::new("backup");
    let path = temp.0.join("part.kpart");
    save_file(&path, b"first", 1).unwrap();
    assert!(
        !backup_path(&path).exists(),
        "nothing to back up the first time"
    );
    save_file(&path, b"second", 1).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"second");
    assert_eq!(std::fs::read(backup_path(&path)).unwrap(), b"first");
    save_file(&path, b"third", 1).unwrap();
    assert_eq!(std::fs::read(backup_path(&path)).unwrap(), b"second");
    assert_eq!(
        backup_path(&path).file_name().unwrap().to_string_lossy(),
        "part.kpart.bak"
    );
    // The option off: the copy is left alone.
    save_file(&path, b"fourth", 0).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"fourth");
    assert_eq!(std::fs::read(backup_path(&path)).unwrap(), b"second");
    assert!(!temp.0.join("part.kpart.tmp").exists());
}

#[test]
fn a_failing_save_leaves_the_original_and_no_partial_file() {
    let temp = Temp::new("fail");
    let path = temp.0.join("part.kpart");
    save_file(&path, b"original", 1).unwrap();
    // The backup copy cannot be written: a folder has its name.
    let bak = backup_path(&path);
    std::fs::create_dir(&bak).unwrap();
    assert!(save_file(&path, b"new", 1).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    std::fs::remove_dir(&bak).unwrap();
    // The target is a folder: refused before anything is written.
    let dir_target = temp.0.join("target.kpart");
    std::fs::create_dir(&dir_target).unwrap();
    assert!(save_file(&dir_target, b"new", 0).is_err());
    assert!(dir_target.is_dir());
    let left: Vec<String> = std::fs::read_dir(&temp.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// A file already lying at the old predictable temporary name
/// (`<name>.tmp`, or `<folder>.tmp` beside a folder named as the target)
/// is never opened, truncated or removed by a save.
#[test]
fn a_save_never_touches_a_file_planted_at_a_temporary_name() {
    let temp = Temp::new("planted");
    let path = temp.0.join("part.kpart");
    let planted = temp.0.join("part.kpart.tmp");
    std::fs::write(&planted, b"planted").unwrap();
    let planted_bak = temp.0.join("part.kpart.bak.tmp");
    std::fs::write(&planted_bak, b"planted bak").unwrap();
    save_file(&path, b"first", 1).unwrap();
    save_file(&path, b"second", 1).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"second");
    assert_eq!(std::fs::read(backup_path(&path)).unwrap(), b"first");
    assert_eq!(std::fs::read(&planted).unwrap(), b"planted");
    assert_eq!(std::fs::read(&planted_bak).unwrap(), b"planted bak");

    // A folder as the target: its sibling `<folder>.tmp` stays as it was.
    let folder = temp.0.join("folder");
    std::fs::create_dir(&folder).unwrap();
    let sibling = temp.0.join("folder.tmp");
    std::fs::write(&sibling, b"sibling").unwrap();
    assert!(write_atomic(&folder, b"x").is_err());
    assert_eq!(std::fs::read(&sibling).unwrap(), b"sibling");
}

/// Links planted at the temporary or backup name do not carry a save
/// out of the folder (where the platform lets the test make links).
#[test]
fn a_save_does_not_follow_links_at_the_temporary_or_backup_name() {
    let temp = Temp::new("links");
    let inside = temp.0.join("inside");
    let outside = temp.0.join("outside");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let victim = outside.join("victim.txt");
    std::fs::write(&victim, b"victim").unwrap();
    let path = inside.join("part.kpart");
    std::fs::write(&path, b"old").unwrap();
    let link = |at: &Path| {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(&victim, at).is_ok();
        #[cfg(windows)]
        return std::os::windows::fs::symlink_file(&victim, at).is_ok();
    };
    if link(&inside.join("part.kpart.tmp")) {
        save_file(&path, b"new", 0).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
    }
    if link(&backup_path(&path)) {
        assert!(save_file(&path, b"newer", 1).is_err());
        assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }
}

/// The content of the copies, the newest first.
fn copies(path: &Path) -> Vec<String> {
    let read = |n| std::fs::read_to_string(older_backup(path, n)).ok();
    (1..=5).map_while(read).collect()
}

/// What lies in the folder besides the file and its copies.
fn left_over(path: &Path) -> Vec<String> {
    let all = std::fs::read_dir(path.parent().unwrap()).unwrap();
    all.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect()
}

fn saved_four_times(temp: &Temp) -> PathBuf {
    let path = temp.0.join("part.kpart");
    for text in ["1", "2", "3", "4"] {
        save_file(&path, text.as_bytes(), 3).unwrap();
    }
    assert_eq!(copies(&path), ["3", "2", "1"]);
    path
}

/// Pressing Save again and again on a file that cannot be written must not
/// use up the earlier versions.
#[test]
fn refused_saves_leave_every_earlier_version() {
    let temp = Temp::new("refused");
    let path = saved_four_times(&temp);
    let set = |read_only: bool| {
        let mut p = std::fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(read_only);
        std::fs::set_permissions(&path, p).unwrap();
    };
    set(true);
    for backups in [3, 1, 0, 3] {
        let e = save_file(&path, b"5", backups).unwrap_err();
        assert!(why(&e).contains("read-only"), "{}", why(&e));
        assert!(write_file(&path, b"5").is_err());
    }
    assert_eq!(std::fs::read(&path).unwrap(), b"4");
    assert_eq!(copies(&path), ["3", "2", "1"]);
    set(false);
    save_file(&path, b"5", 3).unwrap();
    assert_eq!(copies(&path), ["4", "3", "2"]);
    assert_eq!(left_over(&path), [""; 0]);
}

/// Another program has the file open and lets it be read only: all is ready
/// when the last step fails, and goes back.
#[cfg(windows)]
#[test]
fn a_file_held_by_another_program_keeps_its_copies() {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ: u32 = 1;
    let temp = Temp::new("held");
    let path = saved_four_times(&temp);
    let mut open = std::fs::OpenOptions::new();
    let held = open.read(true).share_mode(SHARE_READ).open(&path).unwrap();
    for backups in [3, 1, 2] {
        let e = save_file(&path, b"5", backups).unwrap_err();
        assert!(why(&e).contains("another program"), "{}", why(&e));
    }
    drop(held);
    assert_eq!(std::fs::read(&path).unwrap(), b"4");
    assert_eq!(copies(&path), ["3", "2", "1"]);
    assert_eq!(left_over(&path), [""; 0]);
}

#[test]
fn copies_that_were_turned_go_back() {
    let temp = Temp::new("back");
    let path = saved_four_times(&temp);
    let all: Vec<PathBuf> = (1..=3).map(|n| older_backup(&path, n)).collect();
    let mut turned = Turned::default();
    turned.turn(&all).unwrap();
    let new = Beside::written(&all[0], b"4").unwrap();
    turned.rename(new, &all[0]).unwrap();
    assert_eq!(copies(&path), ["4", "3", "2"]);
    turned.back().unwrap();
    assert_eq!(copies(&path), ["3", "2", "1"]);
    assert_eq!(left_over(&path), [""; 0]);
}

/// A missing copy is a free place: none behind it is pushed out.
#[test]
fn a_free_place_among_the_copies_is_used() {
    let temp = Temp::new("gap");
    let path = saved_four_times(&temp);
    std::fs::remove_file(older_backup(&path, 2)).unwrap();
    save_file(&path, b"5", 3).unwrap();
    assert_eq!(copies(&path), ["4", "3", "1"]);
}

/// A linked file stays linked, and its copies lie beside the file itself.
#[test]
fn a_save_through_a_link_keeps_the_link() {
    let temp = Temp::new("through");
    let (real, link) = (temp.0.join("real"), temp.0.join("part.kpart"));
    std::fs::create_dir(&real).unwrap();
    let real = real.join("shared.kpart");
    std::fs::write(&real, b"1").unwrap();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&real, &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&real, &link);
    if made.is_err() {
        // The system does not let this user make links.
        return;
    }
    save_file(&link, b"2", 1).unwrap();
    write_file(&link, b"3").unwrap();
    let meta = std::fs::symlink_metadata(&link).unwrap();
    assert!(meta.file_type().is_symlink());
    assert_eq!(std::fs::read(&real).unwrap(), b"3");
    assert_eq!(std::fs::read(backup_path(&real)).unwrap(), b"1");
    std::fs::remove_file(&real).unwrap();
    let e = save_file(&link, b"4", 1).unwrap_err();
    assert!(why(&e).contains("a link to one"), "{}", why(&e));
}

/// A file another version of the program made is neither replaced nor turned
/// into a backup copy, by no way of saving; one of this version is.
#[test]
fn a_file_of_another_version_is_never_written_over() {
    let temp = Temp::new("other-version");
    let path = temp.0.join("part.kpart");
    let made = |version: u32| {
        format!(
            r#"{{"document": {{}}, "format": "kpart", "version": {version},
                "written_by": {{"application": "OpenKangal", "version": "9.8.7"}}}}"#
        )
    };
    std::fs::write(&path, made(99)).unwrap();
    let refused = [
        save_file(&path, b"new", 1).unwrap_err(),
        write_file(&path, b"new").unwrap_err(),
    ];
    for e in refused {
        let said = why(&e);
        assert!(said.contains("OpenKangal 9.8.7"), "{said}");
        assert!(said.contains("another name"), "{said}");
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), made(99));
    assert!(!backup_path(&path).exists());
    std::fs::write(&path, made(1)).unwrap();
    save_file(&path, b"new", 1).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    // A file of another kind is written over as ever.
    std::fs::write(&path, [b'{'; 200]).unwrap();
    write_file(&path, b"newer").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"newer");
}
