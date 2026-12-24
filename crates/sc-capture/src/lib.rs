//! Reads the contract page off the game's screen, only when the player presses for it.
//!
//! - [`capture_contract`]: finds the game window by its process and title, takes one picture
//!   (`PrintWindow` with `PW_RENDERFULLCONTENT`, else `Windows.Graphics.Capture`), and reads it.
//! - [`read_picture`]: the same read on a picture file the player dropped.
//!
//! Both read with the Windows OCR (`Windows.Media.Ocr`, English) in two passes ([`panel`]) and
//! return only the text under the "PRIMARY OBJECTIVES" and "DETAILS" headings. The picture is
//! kept in memory for the read and dropped: never written, logged or returned. Windows only;
//! elsewhere both answer [`CaptureError::Unsupported`].

pub mod image;
pub mod panel;

#[cfg(windows)]
mod win;

/// The game's executable, whose window is captured.
pub const GAME_EXE: &str = "StarCitizen.exe";
/// The game window's title as the game sets it; a setting, for the owner to confirm.
pub const DEFAULT_WINDOW_TITLE: &str = "Star Citizen";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CaptureError {
    #[error("Capture works only in Hardpoint on Windows. Paste the contract text instead.")]
    Unsupported,
    #[error(
        "No Star Citizen window titled \"{0}\" was found. Is the game running? Paste the contract text instead, or check the game window title under the Cargo tab's gear (Sources)."
    )]
    NoGameWindow(String),
    #[error(
        "The game is minimised. Restore it (behind other windows is fine) with the contract page open, or paste the text."
    )]
    Minimised,
    #[error(
        "The picture of the game came back empty. Set the game to borderless windowed to capture, or paste the text."
    )]
    Blank,
    #[error(
        "No contract page was found in the picture. Open the contract in mobiGlas with PRIMARY OBJECTIVES showing, or paste the text."
    )]
    NoContractPage,
    #[error(
        "Windows has no English text recognition. Add English (United States) in Settings > Time & language > Language & region, or paste the text."
    )]
    NoOcrLanguage,
    #[error("That file is not a picture Windows can read.")]
    BadPicture,
    #[error("Capture failed ({0}). Paste the contract text instead.")]
    Failed(String),
}

impl CaptureError {
    /// A short code for the page.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::NoGameWindow(_) => "noGameWindow",
            Self::Minimised => "minimised",
            Self::Blank => "blank",
            Self::NoContractPage => "noContractPage",
            Self::NoOcrLanguage => "noOcrLanguage",
            Self::BadPicture => "badPicture",
            Self::Failed(_) => "failed",
        }
    }
}

/// One picture of the game window whose title starts with `title`, read. Blocks for the OCR:
/// call it from a blocking thread.
pub fn capture_contract(title: &str) -> Result<String, CaptureError> {
    #[cfg(windows)]
    {
        win::capture_contract(title)
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        Err(CaptureError::Unsupported)
    }
}

/// A picture file's bytes (PNG, JPEG, BMP), read as a contract page. Blocks for the OCR.
pub fn read_picture(bytes: &[u8]) -> Result<String, CaptureError> {
    #[cfg(windows)]
    {
        win::read_picture(bytes)
    }
    #[cfg(not(windows))]
    {
        let _ = bytes;
        Err(CaptureError::Unsupported)
    }
}

/// The full path of the running game's executable (`<install>\\<channel>\\Bin64\\StarCitizen.exe`),
/// read from its process only; None when it is not running or not on Windows.
pub fn running_game_exe() -> Option<String> {
    #[cfg(windows)]
    {
        win::running_game_exe()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// True where this build can capture and read pictures.
pub const fn available() -> bool {
    cfg!(windows)
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn elsewhere_both_say_to_paste() {
        assert_eq!(
            capture_contract(DEFAULT_WINDOW_TITLE),
            Err(CaptureError::Unsupported)
        );
        assert_eq!(read_picture(&[1, 2, 3]), Err(CaptureError::Unsupported));
        assert!(CaptureError::Unsupported.to_string().contains("Paste"));
        assert!(!available());
    }
}
