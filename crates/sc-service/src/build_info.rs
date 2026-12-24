//! Which build this is: the version, the short commit and the build time (from build.rs). Every
//! build names itself as the public one does; no build calls itself a test build.

use serde::Serialize;
use serde_json::{Map, Value, json};

/// The commit as one run of bytes in the exe, so `strings` finds it: a 7-byte literal alone is
/// copied by immediate stores and never appears whole.
#[used]
static COMMIT_MARK: &str = concat!("hardpoint-commit:", env!("HARDPOINT_COMMIT"));

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    pub version: String,
    pub commit: String,
    /// UTC, `YYYY-MM-DDTHH:MMZ`.
    pub built_at: String,
}

impl Build {
    pub fn current() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            commit: COMMIT_MARK
                .trim_start_matches("hardpoint-commit:")
                .to_owned(),
            built_at: env!("HARDPOINT_BUILT_AT").to_owned(),
        }
    }

    /// The build time as people read it: `2026-12-20 09:14 UTC`.
    pub fn time(&self) -> String {
        let t = self.built_at.trim_end_matches('Z').replacen('T', " ", 1);
        format!("{t} UTC")
    }

    /// The short commit and the build time: `a1b2c3d 2026-12-20 09:14 UTC`.
    pub fn id(&self) -> String {
        format!("{} {}", self.commit, self.time())
    }

    /// One line naming the build, e.g. `0.4.1 build a1b2c3d 2026-12-20 09:14 UTC`.
    pub fn label(&self) -> String {
        format!("{} build {}", self.version, self.id())
    }

    /// What an export records of the build that wrote it.
    pub fn stamp(&self) -> Value {
        json!({ "version": self.version, "commit": self.commit, "builtAt": self.built_at })
    }

    /// The build an export's `build` stamp names, when it is newer than this one: a higher
    /// version, or the same version built later from another commit.
    pub fn newer_stamp(&self, stamp: Option<&Value>) -> Option<Self> {
        let obj: &Map<String, Value> = stamp?.as_object()?;
        let text = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_owned);
        let theirs = Self {
            version: text("version")?,
            commit: text("commit").unwrap_or_default(),
            built_at: text("builtAt").unwrap_or_default(),
        };
        let (a, b) = (
            version_parts(&theirs.version)?,
            version_parts(&self.version)?,
        );
        let newer =
            a > b || (a == b && theirs.commit != self.commit && theirs.built_at > self.built_at);
        newer.then_some(theirs)
    }
}

fn version_parts(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next()??, it.next().flatten().unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(version: &str, commit: &str, at: &str) -> Build {
        Build {
            version: version.into(),
            commit: commit.into(),
            built_at: at.into(),
        }
    }

    #[test]
    fn this_build_has_a_version_commit_and_time() {
        let b = Build::current();
        assert_eq!(b.version, "0.4.2");
        assert_eq!(b.commit, env!("HARDPOINT_COMMIT"));
        assert_eq!(
            b.built_at.len(),
            "2026-12-20T09:14Z".len(),
            "{}",
            b.built_at
        );
        assert!(b.built_at.ends_with('Z'));
    }

    #[test]
    fn labels_read_as_people_write_them() {
        let b = build("0.3.0", "a1b2c3d", "2026-12-20T09:14Z");
        assert_eq!(b.time(), "2026-12-20 09:14 UTC");
        assert_eq!(b.id(), "a1b2c3d 2026-12-20 09:14 UTC");
        assert_eq!(b.label(), "0.3.0 build a1b2c3d 2026-12-20 09:14 UTC");
    }

    #[test]
    fn no_build_calls_itself_a_test_build() {
        let b = Build::current();
        for text in [b.label(), b.version.clone(), b.stamp().to_string()] {
            assert!(!text.to_lowercase().contains("test"), "{text}");
        }
        let settings = include_str!("../../../pages/dash.html");
        assert!(!settings.contains("test build"));
    }

    #[test]
    fn a_stamp_is_newer_by_version_or_by_a_later_build_of_another_commit() {
        let me = build("0.3.0", "a1b2c3d", "2026-12-20T09:14Z");
        let stamp = |v: &str, c: &str, t: &str| json!({ "version": v, "commit": c, "builtAt": t });
        let newer = |s: Value| me.newer_stamp(Some(&s)).map(|b| b.version);
        assert_eq!(
            newer(stamp("0.3.1", "x", "2026-01-01T00:00Z")),
            Some("0.3.1".into())
        );
        assert_eq!(newer(stamp("1.0.0", "x", "")), Some("1.0.0".into()));
        assert_eq!(
            newer(stamp("0.3.0", "b2c3d4e", "2026-12-21T08:00Z")),
            Some("0.3.0".into())
        );
        assert_eq!(newer(stamp("0.3.0", "a1b2c3d", "2026-12-21T08:00Z")), None);
        assert_eq!(newer(stamp("0.3.0", "b2c3d4e", "2026-12-19T08:00Z")), None);
        assert_eq!(newer(stamp("0.2.0", "x", "2027-01-01T00:00Z")), None);
        assert_eq!(me.newer_stamp(None), None);
        assert_eq!(me.newer_stamp(Some(&json!("0.9.0"))), None);
        assert_eq!(me.newer_stamp(Some(&json!({ "version": "soon" }))), None);
    }
}
