//! The build guard on pages/ (build/strays.rs, run by build.rs): a file git does not track stops
//! the build, ignored or not, and so does one staged but not committed; a clean tree passes;
//! without a git work tree of its own it cannot check.

#[path = "../build/strays.rs"]
mod strays;

use std::fs;
use std::path::Path;
use std::process::Command;

use strays::{Strays, check};

fn git(root: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn commit(root: &Path) {
    git(
        root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "pages",
        ],
    );
}

#[test]
fn a_stray_in_pages_is_refused_and_a_clean_tree_passes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    fs::create_dir_all(root.join("pages/tabs")).unwrap();
    fs::write(root.join("pages/dash.html"), "<!DOCTYPE html>").unwrap();
    fs::write(root.join(".gitignore"), "*.bak\n").unwrap();
    git(root, &["add", "pages/dash.html", ".gitignore"]);
    commit(root);
    assert_eq!(check(root, "pages/"), Strays::Clean);

    fs::write(root.join("pages/tabs/notes.txt"), "draft").unwrap();
    assert_eq!(
        check(root, "pages/"),
        Strays::Found(vec!["pages/tabs/notes.txt".to_owned()])
    );
    fs::remove_file(root.join("pages/tabs/notes.txt")).unwrap();

    // Ignored is no excuse: it would be embedded all the same.
    fs::write(root.join("pages/dash.html.bak"), "old").unwrap();
    assert_eq!(
        check(root, "pages/"),
        Strays::Found(vec!["pages/dash.html.bak".to_owned()])
    );
    fs::remove_file(root.join("pages/dash.html.bak")).unwrap();

    // A file outside pages/ is not this guard's business.
    fs::write(root.join("scratch.txt"), "x").unwrap();
    assert_eq!(check(root, "pages/"), Strays::Clean);
}

#[test]
fn without_a_work_tree_it_cannot_check() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    assert!(matches!(check(dir.path(), "pages/"), Strays::NoGit(_)));
}

#[test]
fn a_file_staged_but_not_committed_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/dash.html"), "<!DOCTYPE html>").unwrap();
    fs::write(root.join(".gitignore"), "*.bak\n").unwrap();
    git(root, &["add", "pages/dash.html", ".gitignore"]);
    commit(root);
    fs::write(root.join("pages/draft.html.bak"), "draft").unwrap();
    git(root, &["add", "-f", "pages/draft.html.bak"]);
    assert_eq!(
        check(root, "pages/"),
        Strays::Found(vec!["pages/draft.html.bak".to_owned()])
    );

    // An edit to a committed file is a dev build's business; the release script refuses it.
    git(root, &["rm", "-q", "--cached", "pages/draft.html.bak"]);
    fs::remove_file(root.join("pages/draft.html.bak")).unwrap();
    fs::write(root.join("pages/dash.html"), "<!DOCTYPE html><p>edit").unwrap();
    git(root, &["add", "pages/dash.html"]);
    assert_eq!(check(root, "pages/"), Strays::Clean);
}

#[test]
fn a_source_tree_inside_another_work_tree_is_not_checked() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    let root = dir.path().join("unpacked/hardpoint");
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/dash.html"), "<!DOCTYPE html>").unwrap();
    assert!(matches!(check(&root, "pages/"), Strays::NoGit(_)));
}
