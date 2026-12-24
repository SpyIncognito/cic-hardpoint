//! The two-pass read of a contract page, independent of the OCR engine.
//!
//! - **Pass one** reads the whole picture only to find the "PRIMARY OBJECTIVES" and "DETAILS"
//!   headings by their word rectangles. Its words are dropped as soon as the panels are found:
//!   the rest of the screen (the offer list, the bottom bar with the player's name and balance)
//!   is never kept, returned or logged.
//! - **Pass two** reads only the panel under each heading, once at its own size and once at twice
//!   the size, and takes amounts ("0/24", "8 SCU") from the enlarged read where the first is
//!   unclear. Where the two reads give different digits, the digits are replaced by "S" so the
//!   parser marks them for checking rather than guess.

use crate::CaptureError;
use crate::image::{Bgra, fit};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect {
            x,
            y,
            w: self.right().max(o.right()) - x,
            h: self.bottom().max(o.bottom()) - y,
        }
    }
    fn overlaps_rows(&self, o: &Rect) -> bool {
        let overlap = self.bottom().min(o.bottom()) - self.y.max(o.y);
        overlap > 0.5 * self.h.min(o.h)
    }
    fn scaled(&self, f: f32) -> Rect {
        Rect {
            x: self.x * f,
            y: self.y * f,
            w: self.w * f,
            h: self.h * f,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub rect: Rect,
}

/// One line as the OCR engine groups it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    pub words: Vec<Word>,
}

impl Line {
    pub fn text(&self) -> String {
        self.words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Button labels on the row below the panels; a panel ends above them.
const END_MARKS: [&str; 6] = ["ABANDON", "SHARE", "UNTRACK", "TRACK", "ACCEPT", "DECLINE"];
/// A gap of this many heading heights below a panel's last line ends the panel.
const GAP_HEADINGS: f32 = 4.0;
/// Pass two reads at this scale too, for the digits.
const DIGIT_SCALE: f32 = 2.0;

fn heading_word(w: &Word, text: &str) -> bool {
    w.text.trim_end_matches(':') == text
}

/// The headings' rectangles: (objectives, details). Upper case only, as the game draws them, so
/// a "details" in the body text is not taken.
fn find_headings(words: &[Word]) -> (Option<Rect>, Option<Rect>) {
    let objectives = words
        .iter()
        .filter(|w| heading_word(w, "PRIMARY"))
        .find_map(|p| {
            words
                .iter()
                .find(|o| {
                    heading_word(o, "OBJECTIVES")
                        && o.rect.x > p.rect.x
                        && o.rect.x - p.rect.right() < 2.0 * p.rect.h
                        && p.rect.overlaps_rows(&o.rect)
                })
                .map(|o| p.rect.union(&o.rect))
        });
    let mut details: Vec<Rect> = words
        .iter()
        .filter(|w| heading_word(w, "DETAILS"))
        .map(|w| w.rect)
        .collect();
    match objectives {
        Some(o) => details.sort_by(|a, b| (a.y - o.y).abs().total_cmp(&(b.y - o.y).abs())),
        None => details.sort_by(|a, b| b.h.total_cmp(&a.h)),
    }
    (objectives, details.first().copied())
}

/// The panel under `heading`, or None when nothing is under it. `other` is the other heading.
fn region(
    heading: Rect,
    other: Option<Rect>,
    words: &[Word],
    width: f32,
    height: f32,
) -> Option<Rect> {
    let left = (heading.x - heading.h).max(0.0);
    let top = heading.bottom();
    // Side by side: this panel ends where the other begins.
    let right = other
        .filter(|o| o.x > heading.x && o.overlaps_rows(&heading))
        .map_or(width, |o| o.x - 0.5 * o.h);
    let mut bottom = height;
    // Stacked: this panel ends at the heading below it.
    if let Some(o) = other.filter(|o| o.y > top && o.right() > left && o.x < right) {
        bottom = bottom.min(o.y);
    }
    for w in words
        .iter()
        .filter(|w| END_MARKS.contains(&w.text.as_str()) && w.rect.y > top)
    {
        bottom = bottom.min(w.rect.y);
    }
    let mut inside: Vec<&Rect> = words
        .iter()
        .map(|w| &w.rect)
        .filter(|r| {
            let cx = r.x + r.w / 2.0;
            cx >= left && cx < right && r.y >= top && r.bottom() <= bottom
        })
        .collect();
    inside.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut last = None::<f32>;
    for r in inside {
        let reach = last.unwrap_or(top);
        if r.y - reach > GAP_HEADINGS * heading.h {
            break;
        }
        last = Some(reach.max(r.bottom()));
    }
    let last = last?;
    let bottom = bottom.min(last + 0.5 * heading.h);
    Some(Rect {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    })
}

/// The panels to read, objectives first, in the picture's pixels. An error when the page has no
/// "PRIMARY OBJECTIVES" heading.
pub fn panels(words: &[Word], width: u32, height: u32) -> Result<Vec<Rect>, CaptureError> {
    let (objectives, details) = find_headings(words);
    let objectives = objectives.ok_or(CaptureError::NoContractPage)?;
    let (w, h) = (width as f32, height as f32);
    Ok([
        region(objectives, details, words, w, h),
        details.and_then(|d| region(d, Some(objectives), words, w, h)),
    ]
    .into_iter()
    .flatten()
    .collect())
}

/// Reads the contract page in `image`: the text under its two headings, one line per OCR line,
/// for the contract parser. `ocr` reads one picture; `max_side` is the OCR's largest side.
pub fn read_contract(
    image: &Bgra,
    max_side: u32,
    mut ocr: impl FnMut(&Bgra) -> Result<Vec<Line>, CaptureError>,
) -> Result<String, CaptureError> {
    let panels = {
        let factor = fit(image.width, image.height, max_side, 1.0);
        let lines = if factor < 1.0 {
            ocr(&image.scale(factor))?
        } else {
            ocr(image)?
        };
        let words: Vec<Word> = lines
            .into_iter()
            .flat_map(|l| l.words)
            .map(|w| Word {
                rect: w.rect.scaled(1.0 / factor),
                ..w
            })
            .collect();
        panels(&words, image.width, image.height)?
        // Pass one's words end here.
    };
    let mut out = Vec::new();
    for panel in panels {
        let Some(crop) = image.crop(panel) else {
            continue;
        };
        let factor = fit(crop.width, crop.height, max_side, 1.0);
        let base = text_of(&if factor < 1.0 {
            ocr(&crop.scale(factor))?
        } else {
            ocr(&crop)?
        });
        let big = fit(crop.width, crop.height, max_side, DIGIT_SCALE);
        let text = if big > factor * 1.5 {
            merge_digits(&base, &text_of(&ocr(&crop.scale(big))?))
        } else {
            base
        };
        out.push(text);
    }
    Ok(out.join("\n"))
}

fn text_of(lines: &[Line]) -> String {
    lines.iter().map(Line::text).collect::<Vec<_>>().join("\n")
}

fn digitish(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'O' | 'o' | 'S' | 's'))
}

fn clean(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_digit() || c == '/')
}

/// The amounts in `text`, in order, as (line, word index, word without trailing punctuation):
/// "a/b" with both sides digit-like, or a digit-like word before "SCU".
fn amounts(text: &str) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    for (li, line) in text.lines().enumerate() {
        let words: Vec<&str> = line.split_whitespace().collect();
        for (wi, w) in words.iter().enumerate() {
            let core = w.trim_end_matches(['.', ',', ':', ';']);
            let fraction = core
                .split_once('/')
                .is_some_and(|(a, b)| digitish(a) && digitish(b));
            let before_scu = digitish(core)
                && words
                    .get(wi + 1)
                    .is_some_and(|n| n.trim_end_matches(['.', ',']).eq_ignore_ascii_case("scu"));
            if fraction || before_scu {
                found.push((li, wi, core.to_string()));
            }
        }
    }
    found
}

/// One amount from two reads: the enlarged one where the first is unclear, "S" for each digit
/// where both are clear and disagree.
fn pick(base: &str, big: &str) -> String {
    if base == big || !clean(big) {
        return base.to_string();
    }
    if !clean(base) {
        return big.to_string();
    }
    let parts = |s: &str| s.split('/').map(str::to_string).collect::<Vec<_>>();
    let (a, b) = (parts(base), parts(big));
    if a.len() != b.len() {
        return "S".repeat(base.len());
    }
    a.iter()
        .zip(&b)
        .map(|(x, y)| {
            if x == y {
                x.clone()
            } else {
                "S".repeat(x.len().max(1))
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The first read with its amounts settled against the enlarged read. When the two reads found
/// a different number of amounts they cannot be paired, and the first read stands.
pub fn merge_digits(base: &str, big: &str) -> String {
    let (a, b) = (amounts(base), amounts(big));
    if a.len() != b.len() {
        return base.to_string();
    }
    let mut lines: Vec<Vec<String>> = base
        .lines()
        .map(|l| l.split_whitespace().map(str::to_string).collect())
        .collect();
    for ((li, wi, x), (_, _, y)) in a.iter().zip(&b) {
        let chosen = pick(x, y);
        if &chosen != x {
            let word = &mut lines[*li][*wi];
            let tail = word[x.len()..].to_string();
            *word = chosen + &tail;
        }
    }
    lines
        .iter()
        .map(|l| l.join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: f32, y: f32, w: f32, h: f32) -> Word {
        Word {
            text: text.into(),
            rect: Rect { x, y, w, h },
        }
    }

    /// The layout of a 1590 x 1000 contract page: details on the left, objectives on the right,
    /// buttons at the bottom, and a bottom bar below them with a name and a balance.
    fn page() -> Vec<Word> {
        let mut words = vec![
            word("Cargo", 40.0, 60.0, 100.0, 40.0),
            word("DETAILS", 45.0, 192.0, 140.0, 30.0),
            word("PRIMARY", 780.0, 192.0, 160.0, 30.0),
            word("OBJECTIVES", 950.0, 192.0, 190.0, 30.0),
            word("Hi,", 45.0, 245.0, 30.0, 20.0),
            word("containers", 45.0, 632.0, 100.0, 20.0),
            word("Deliver", 812.0, 245.0, 80.0, 22.0),
            word("SCU", 940.0, 272.0, 40.0, 22.0),
            word("Collect", 846.0, 637.0, 80.0, 22.0),
            // Signed off after a gap of under four heading heights: still the details panel.
            word("Regards,", 40.0, 702.0, 90.0, 20.0),
            word("ABANDON", 20.0, 918.0, 120.0, 28.0),
            word("SHARE", 1240.0, 915.0, 90.0, 28.0),
            word("PlayerName", 60.0, 975.0, 120.0, 20.0),
            word("1,234", 1400.0, 975.0, 60.0, 20.0),
        ];
        // The lines between, every 40 px in each panel.
        for i in 0..9 {
            let y = 300.0 + 40.0 * i as f32;
            words.push(word("text", 45.0, y, 200.0, 20.0));
            words.push(word("text", 812.0, y, 200.0, 22.0));
        }
        words
    }

    #[test]
    fn panels_sit_under_their_headings_and_stop_above_the_buttons() {
        let regions = panels(&page(), 1590, 1000).unwrap();
        assert_eq!(regions.len(), 2);
        let (objectives, details) = (regions[0], regions[1]);
        assert_eq!(objectives.y, 222.0);
        assert!(objectives.x < 780.0 && objectives.x > 700.0 && objectives.right() == 1590.0);
        assert!(
            objectives.bottom() > 659.0 && objectives.bottom() < 700.0,
            "{objectives:?}"
        );
        assert!(details.x < 45.0 && details.right() < 780.0 && details.right() > 700.0);
        assert!(
            details.bottom() > 722.0 && details.bottom() < 918.0,
            "{details:?}"
        );
        // Neither panel reaches the bottom bar's name or balance.
        for r in regions {
            assert!(r.bottom() < 975.0);
        }
    }

    #[test]
    fn a_long_gap_ends_a_panel_without_buttons() {
        let mut words = page();
        words.retain(|w| !END_MARKS.contains(&w.text.as_str()));
        let regions = panels(&words, 1590, 1000).unwrap();
        // The objectives' last line is at 637; the bottom bar at 975 is too far below.
        assert!(regions[0].bottom() < 700.0);
        assert!(regions[1].bottom() < 975.0);
    }

    #[test]
    fn stacked_headings_split_top_and_bottom() {
        let words = vec![
            word("PRIMARY", 100.0, 100.0, 160.0, 30.0),
            word("OBJECTIVES", 270.0, 100.0, 190.0, 30.0),
            word("Deliver", 100.0, 150.0, 80.0, 22.0),
            word("DETAILS", 100.0, 300.0, 140.0, 30.0),
            word("up", 100.0, 350.0, 30.0, 22.0),
        ];
        let regions = panels(&words, 800, 600).unwrap();
        assert_eq!(regions[0].bottom(), 172.0 + 15.0);
        assert_eq!(regions[1].y, 330.0);
    }

    #[test]
    fn no_objectives_heading_is_not_a_contract_page() {
        let words = vec![
            word("DETAILS", 45.0, 192.0, 140.0, 30.0),
            word("primary", 0.0, 0.0, 10.0, 10.0),
        ];
        assert!(matches!(
            panels(&words, 100, 100),
            Err(CaptureError::NoContractPage)
        ));
        // A lower-case "objectives" in the body text is not the heading.
        let body = vec![
            word("PRIMARY", 0.0, 0.0, 50.0, 20.0),
            word("objectives", 55.0, 0.0, 60.0, 20.0),
        ];
        assert!(panels(&body, 100, 100).is_err());
    }

    #[test]
    fn amounts_come_from_the_enlarged_read_where_the_first_is_unclear() {
        let base = "Deliver Tungsten to NB Int. Spaceport on microTech: O/S SCU\nup to 8 SCU.";
        let big = "Deliver Tungsten to NB Int. Spaceport on microTech: 0/5 SCU\nup to 8 SCU.";
        assert_eq!(merge_digits(base, big), big);
        // Clear in both and different: marked, never guessed.
        assert_eq!(
            merge_digits("to X: 0/24 SCU", "to X: 0/21 SCU"),
            "to X: 0/SS SCU"
        );
        // Unclear in the enlarged read: the first stands.
        assert_eq!(
            merge_digits("to X: 0/24 SCU", "to X: O/24 SCU"),
            "to X: 0/24 SCU"
        );
        // The reads found different numbers of amounts: the first stands.
        assert_eq!(
            merge_digits("a 0/1 SCU b 0/2 SCU", "a 0/1 SCU"),
            "a 0/1 SCU b 0/2 SCU"
        );
        // Trailing punctuation is kept.
        assert_eq!(
            merge_digits("microTech: O/12.", "microTech: 0/12"),
            "microTech: 0/12."
        );
    }

    /// A fake OCR over a synthetic page: pass one sees the whole screen, pass two sees only the
    /// crops. Whatever is outside the panels (the name in the bottom bar) never reaches the text.
    #[test]
    fn two_passes_read_only_the_panels() {
        let image = Bgra::new(1590, 1000, vec![0; 1590 * 1000 * 4]).unwrap();
        let mut calls = Vec::new();
        let text = read_contract(&image, 10_000, |img| {
            calls.push((img.width, img.height));
            if img.width == 1590 {
                return Ok(vec![Line { words: page() }]);
            }
            let objectives = img.width > 1600 || (img.width > 750 && img.width < 900);
            let amount = if img.width > 1600 { "0/24" } else { "O/24" };
            Ok(vec![Line {
                words: if objectives {
                    vec![
                        word("Deliver", 0.0, 0.0, 1.0, 1.0),
                        word("Spirits", 0.0, 0.0, 1.0, 1.0),
                        word("to", 0.0, 0.0, 1.0, 1.0),
                        word("Levski:", 0.0, 0.0, 1.0, 1.0),
                        word(amount, 0.0, 0.0, 1.0, 1.0),
                        word("SCU", 0.0, 0.0, 1.0, 1.0),
                    ]
                } else {
                    vec![
                        word("up", 0.0, 0.0, 1.0, 1.0),
                        word("to", 0.0, 0.0, 1.0, 1.0),
                        word("8", 0.0, 0.0, 1.0, 1.0),
                        word("SCU.", 0.0, 0.0, 1.0, 1.0),
                    ]
                },
            }])
        })
        .unwrap();
        assert_eq!(text, "Deliver Spirits to Levski: 0/24 SCU\nup to 8 SCU.");
        assert!(!text.contains("PlayerName") && !text.contains("1,234"));
        // One full read, then each panel at its size and at twice its size.
        assert_eq!(calls.len(), 5);
        assert_eq!(calls[0], (1590, 1000));
    }

    #[test]
    fn a_picture_over_the_ocr_limit_is_read_smaller_and_mapped_back() {
        let image = Bgra::new(400, 250, vec![0; 400 * 250 * 4]).unwrap();
        let mut first = true;
        let result = read_contract(&image, 200, |img| {
            if first {
                first = false;
                assert_eq!((img.width, img.height), (200, 125));
                // Headings in the halved picture's pixels.
                return Ok(vec![Line {
                    words: vec![
                        word("PRIMARY", 10.0, 10.0, 40.0, 8.0),
                        word("OBJECTIVES", 55.0, 10.0, 50.0, 8.0),
                        word("Deliver", 10.0, 25.0, 30.0, 6.0),
                    ],
                }]);
            }
            assert!(img.width <= 200 && img.height <= 200);
            Ok(vec![])
        });
        assert_eq!(result.unwrap(), "");
    }
}
