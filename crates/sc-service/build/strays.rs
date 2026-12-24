//! The build guard for the embedded pages: `pages.rs` serves every file in `pages/` on the LAN,
//! so only committed files may get in: not one git does not track (untracked or ignored), nor one
//! new in the index only (`git add -f` included). Edits to committed files pass, for dev builds;
//! `tools/build-release.sh` refuses those. Shared by `build.rs` and its test.

use std::path::Path;
use std::process::Command;

/// What git says of `folder` (relative to `root`).
#[derive(Debug, PartialEq, Eq)]
pub enum Strays {
    Clean,
    /// Files in the folder that are not committed: untracked, ignored or only staged.
    Found(Vec<String>),
    /// No git, or `root` is not the top of a git work tree of its own (a source tree unpacked
    /// inside another repository is not that repository's): nothing can be checked.
    NoGit(String),
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| format!("git did not run: {e}"))?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        Err(String::from_utf8_lossy(&o.stderr)
            .lines()
            .next()
            .unwrap_or("git failed")
            .to_owned())
    }
}

fn names(out: &[u8]) -> impl Iterator<Item = String> + '_ {
    out.split(|&b| b == 0)
        .filter(|f| !f.is_empty())
        .map(|f| String::from_utf8_lossy(f).into_owned())
}

pub fn check(root: &Path, folder: &str) -> Strays {
    let top = match git(root, &["rev-parse", "--show-toplevel"]) {
        Ok(top) => String::from_utf8_lossy(&top).trim().to_owned(),
        Err(why) => return Strays::NoGit(why),
    };
    if Path::new(&top).canonicalize().ok() != root.canonicalize().ok() {
        return Strays::NoGit("the source is inside another git work tree".to_owned());
    }
    // `--others` without `--exclude-standard` lists ignored files too. Both list paths from the
    // top, which is `root`.
    let lists = [
        git(root, &["ls-files", "--others", "-z", "--", folder]),
        git(
            root,
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--diff-filter=A",
                "--",
                folder,
            ],
        ),
    ];
    let mut files = Vec::new();
    for list in lists {
        match list {
            Ok(out) => files.extend(names(&out)),
            Err(why) => return Strays::NoGit(why),
        }
    }
    if files.is_empty() {
        Strays::Clean
    } else {
        Strays::Found(files)
    }
}
