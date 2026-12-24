//! The app's own settings file, `app-settings.json` in the settings folder, beside the service's
//! files (the service keeps the dashboard's time settings in it too). Read leniently: a missing or unreadable file, or a field that is not understood, falls
//! back to the default for that field.

use std::path::Path;

use serde_json::Value;

pub const FILE: &str = sc_service::time_settings::FILE;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    /// Show the splash at launch (`"splash": false` turns it off).
    pub splash: bool,
    /// The note that closing the window leaves the app in the tray has been shown.
    pub tray_notice_shown: bool,
}

pub const TRAY_NOTICE_SHOWN: &str = "trayNoticeShown";

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            splash: true,
            tray_notice_shown: false,
        }
    }
}

impl AppSettings {
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut problems = vec![];
        let mut settings = Self::default();
        let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else {
            problems.push("not a JSON object; the defaults are used".to_owned());
            return (settings, problems);
        };
        match obj.get("splash") {
            None => {}
            Some(Value::Bool(b)) => settings.splash = *b,
            Some(_) => problems.push("splash must be true or false".to_owned()),
        }
        match obj.get(TRAY_NOTICE_SHOWN) {
            None => {}
            Some(Value::Bool(b)) => settings.tray_notice_shown = *b,
            Some(_) => problems.push(format!("{TRAY_NOTICE_SHOWN} must be true or false")),
        }
        (settings, problems)
    }

    /// The file in `dir`; the defaults when it is not there. Problems are logged.
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let (settings, problems) = Self::parse(&text);
        for p in problems {
            tracing::warn!("[settings] {}: {p}", path.display());
        }
        settings
    }

    /// Records that the tray note was shown, keeping every other field of the file.
    pub fn mark_tray_notice_shown(dir: &Path) -> std::io::Result<()> {
        sc_service::app_settings::write_field(&dir.join(FILE), TRAY_NOTICE_SHOWN, Value::Bool(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splash_is_on_unless_the_file_turns_it_off() {
        let dir = tempfile::tempdir().unwrap();
        assert!(AppSettings::load(dir.path()).splash);
        std::fs::write(dir.path().join(FILE), r#"{ "splash": false, "future": 1 }"#).unwrap();
        assert!(!AppSettings::load(dir.path()).splash);
    }

    #[test]
    fn the_tray_note_is_marked_once_and_other_fields_stay() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!AppSettings::load(dir.path()).tray_notice_shown);
        std::fs::write(
            dir.path().join(FILE),
            r#"{ "splash": false, "timeZone": "UTC" }"#,
        )
        .unwrap();
        AppSettings::mark_tray_notice_shown(dir.path()).unwrap();
        let loaded = AppSettings::load(dir.path());
        assert!(loaded.tray_notice_shown);
        assert!(!loaded.splash);
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(text.contains("\"timeZone\": \"UTC\""), "{text}");
    }

    #[test]
    fn a_v0_1_1_settings_file_reads_without_problems() {
        let text = include_str!("../../sc-service/tests/fixtures/app-settings-v0.1.1.json");
        assert_eq!(
            AppSettings::parse(text),
            (
                AppSettings {
                    splash: false,
                    ..AppSettings::default()
                },
                vec![]
            )
        );
    }

    #[test]
    fn a_bad_file_or_field_falls_back_with_a_reason() {
        assert_eq!(
            AppSettings::parse("[1]"),
            (
                AppSettings::default(),
                vec!["not a JSON object; the defaults are used".to_owned()]
            )
        );
        assert_eq!(
            AppSettings::parse(r#"{ "splash": "no" }"#),
            (
                AppSettings::default(),
                vec!["splash must be true or false".to_owned()]
            )
        );
    }
}
