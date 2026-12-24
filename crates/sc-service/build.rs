//! The pages are embedded from pages/ at the repository root; rebuild when any of them changes,
//! including a file added to the folder. Also the build id the app shows: the short commit and
//! the time of the build, set again when the commit changes. The build refuses a file in pages/
//! that is not committed (build/strays.rs).
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "build/strays.rs"]
mod strays;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// UTC from Unix seconds as `YYYY-MM-DDTHH:MMZ` (days to civil date after H. Hinnant).
fn utc(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).expect("a date before the year 25 million");
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60
    )
}

/// Every file in pages/ is embedded and served on the LAN: one not committed (a draft, an
/// editor's backup, a file someone dropped there or staged) would ship with the app.
fn refuse_strays() {
    match strays::check(Path::new("../.."), "pages/") {
        strays::Strays::Clean => {}
        strays::Strays::NoGit(why) => println!(
            "cargo:warning=pages/ not checked for files not committed ({why}); every file in it is embedded"
        ),
        strays::Strays::Found(files) => {
            eprintln!(
                "pages/ holds files not committed (untracked, ignored, or only staged). Every file in pages/ is embedded in the app and served on the LAN, so the build stops. Commit them or move them out:"
            );
            for f in &files {
                eprintln!("  {f}");
            }
            std::process::exit(1);
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=../../pages");
    println!("cargo:rerun-if-changed=build/strays.rs");
    refuse_strays();
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-env-changed=HARDPOINT_COMMIT");
    let mut watched = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    watched.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for name in watched {
        if let Some(path) = git(&["rev-parse", "--git-path", &name]) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    // The release script sets HARDPOINT_COMMIT so the id does not depend on git being reachable here.
    let commit = std::env::var("HARDPOINT_COMMIT")
        .ok()
        .filter(|c| !c.is_empty())
        .or_else(|| git(&["rev-parse", "--short=7", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_owned());
    let secs = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        });
    println!("cargo:rustc-env=HARDPOINT_COMMIT={commit}");
    println!("cargo:rustc-env=HARDPOINT_BUILT_AT={}", utc(secs));
}
