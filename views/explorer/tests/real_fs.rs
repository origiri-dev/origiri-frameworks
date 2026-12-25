//! The picker against the real file system (a scratch folder under the temp dir).

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use origiri_explorer::{FilePicker, Filter, Outcome, PickerMode, Reject, StdFs};

/// A scratch folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("origiri-explorer-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }

    fn picker(&self, mode: PickerMode) -> FilePicker {
        FilePicker::new(Rc::new(StdFs), mode, &self.0, vec![Filter::all()])
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(p: &mut FilePicker) -> Vec<String> {
    p.list().into_iter().map(|e| e.name).collect()
}

#[test]
fn lists_real_entries_with_size_and_kind() {
    let s = Scratch::new("list");
    s.file("b.txt", b"hello");
    s.file("a10.txt", b"");
    s.file("a2.txt", b"");
    s.file("sub/x.txt", b"");
    let mut p = s.picker(PickerMode::OpenFile);
    assert_eq!(names(&mut p), ["sub", "a2.txt", "a10.txt", "b.txt"]);
    let b = p.list().into_iter().find(|e| e.name == "b.txt").unwrap();
    assert_eq!((b.size, b.is_dir, b.is_symlink), (5, false, false));
    assert!(b.modified.is_some());
}

#[test]
fn an_unreadable_folder_reports_why_instead_of_looking_empty() {
    let s = Scratch::new("missing");
    let mut p = s.picker(PickerMode::OpenFile);
    assert_eq!(p.error(), None);
    p.navigate(s.0.join("gone"));
    assert!(p.list().is_empty());
    let msg = p.error().expect("an error is reported");
    assert!(msg.contains("gone"), "{msg}");
    p.up();
    assert_eq!(p.error(), None);
}

#[cfg(unix)]
#[test]
fn symlinks_are_flagged_and_broken_ones_marked() {
    let s = Scratch::new("links");
    let target = s.file("target.txt", b"x");
    std::os::unix::fs::symlink(&target, s.0.join("good")).unwrap();
    std::os::unix::fs::symlink(s.0.join("nothing"), s.0.join("broken")).unwrap();
    let mut p = s.picker(PickerMode::OpenFile);
    let list = p.list();
    let good = list.iter().find(|e| e.name == "good").unwrap();
    let broken = list.iter().find(|e| e.name == "broken").unwrap();
    assert!(good.is_symlink && !good.is_broken_link);
    assert!(broken.is_symlink && broken.is_broken_link);
}

#[test]
fn create_folder_makes_selects_and_validates() {
    let s = Scratch::new("mkdir");
    s.file("old/a.txt", b"");
    let mut p = s.picker(PickerMode::Save);
    let made = p.create_folder("fresh").unwrap();
    assert!(made.is_dir());
    assert!(p.is_selected(&made));
    assert!(names(&mut p).contains(&"fresh".to_string()));
    assert!(
        p.create_folder("fresh")
            .unwrap_err()
            .contains("already exists")
    );
    for bad in ["", "  ", ".", "..", "a/b", "a\\b"] {
        assert!(p.create_folder(bad).is_err(), "{bad:?} must be refused");
    }
}

#[test]
fn save_needs_an_existing_parent_folder() {
    let s = Scratch::new("save");
    let mut p = s.picker(PickerMode::Save);
    p.set_file_name("nope/inside.txt");
    assert_eq!(
        p.confirm(),
        Outcome::Rejected(Reject::ParentNotFound(s.0.join("nope")))
    );
    p.set_file_name("fine.txt");
    assert_eq!(p.confirm(), Outcome::Done(vec![s.0.join("fine.txt")]));
}

#[test]
fn open_rejects_files_and_folders_together() {
    let s = Scratch::new("mixed");
    s.file("a.txt", b"");
    s.file("dir/b.txt", b"");
    let mut p = s.picker(PickerMode::OpenFiles);
    p.click(&s.0.join("a.txt"), false, false);
    p.click(&s.0.join("dir"), true, false);
    assert_eq!(p.confirm(), Outcome::Rejected(Reject::MixedSelection));
}

#[test]
fn cancel_is_an_outcome() {
    let s = Scratch::new("cancel");
    assert_eq!(s.picker(PickerMode::OpenFile).cancel(), Outcome::Cancelled);
}

#[test]
fn hidden_files_follow_the_toggle() {
    let s = Scratch::new("hidden");
    s.file(".secret", b"");
    s.file("shown", b"");
    let mut p = s.picker(PickerMode::OpenFile);
    assert_eq!(names(&mut p), ["shown"]);
    p.set_show_hidden(true);
    assert_eq!(names(&mut p), [".secret", "shown"]);
}

#[test]
fn folder_picking_returns_the_folder_and_lists_no_files() {
    let s = Scratch::new("folder");
    s.file("f.txt", b"");
    s.file("d/g.txt", b"");
    let mut p = s.picker(PickerMode::PickFolder);
    assert_eq!(names(&mut p), ["d"]);
    p.click(Path::new(&s.0.join("d")), false, false);
    assert_eq!(p.confirm(), Outcome::Done(vec![s.0.join("d")]));
}
