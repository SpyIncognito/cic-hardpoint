//! Reads contract items from the game's objective text (telemetry and the log) and from the
//! contract page (pasted text, or text read from a screenshot).
//!
//! The patterns are the game's English templates (`delivery-text-templates.md`):
//! - `hauling_deliver_resource_objective`: "Deliver <item> to <place>: <done>/<total> SCU", the
//!   contract page's addressed form, tried first; `HaulCargo_obj_itemspecifics_02` is the same
//!   without "SCU";
//! - `HaulCargo_obj_itemspecifics_01`: "Deliver <done>/<total> SCU of <item> to <place>", the
//!   objective line telemetry and the log send;
//! - `delivery_pickup_long` and `hauling_collect_objective`: "Collect <item> from <place>.";
//! - the largest box, from the details: "up to <n> SCU" or "<n> SCU or smaller".
//!
//! Text read from a screenshot is fixed first: "O" to 0 inside numbers, "scu" to "SCU", stray full
//! stops, wrapped lines joined, a leading lone "O" bullet dropped. A digit that could be read two
//! ways (an "S" is 5 or 8) is left unread and marked for checking, never guessed.

use crate::boxes::BoxSize;
use serde::{Deserialize, Serialize};

/// A field the player must check before the item enters the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub field: Field,
    /// The text as read.
    pub read: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Done,
    Total,
    LargestBox,
}

/// One cargo item read from the text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedItem {
    pub commodity: String,
    /// SCU delivered so far; None when unread (see `checks`).
    pub done: Option<u32>,
    /// SCU to deliver; None when unread or not given.
    pub total: Option<u32>,
    pub pickup: Option<String>,
    /// The destination text. None while the game names only a system.
    pub destination: Option<String>,
    /// The system named in place of a destination ("Stanton" for "Stanton System").
    pub destination_system: Option<String>,
    pub checks: Vec<Check>,
}

/// What a contract page gave.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedPage {
    pub items: Vec<ParsedItem>,
    /// The largest box the contract allows, a ceiling only.
    pub largest_box: Option<BoxSize>,
    pub checks: Vec<Check>,
}

/// A contract title without the mod's tags and "| from > to" part, with those places kept as a
/// suggestion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Title {
    pub text: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// Strips `<EM4>[...]</EM4>`, `[BP]`, `[BP]*` and `[n Rep]` from a title, and splits off a
/// "| from > to" part.
pub fn clean_title(title: &str) -> Title {
    let mut text = remove_between(title, "<EM4>", "</EM4>");
    // Other emphasis tags (<EM3>DIRECT</EM3>) keep their words; only the markers go.
    text = remove_em_markers(&text);
    for tag in ["[BP]*", "[BP]"] {
        text = text.replace(tag, " ");
    }
    text = remove_rep_tags(&text);
    let (mut base, mut from, mut to) = (text.as_str(), None, None);
    if let Some(i) = text.rfind('|')
        && let Some((a, b)) = text[i + 1..].split_once(" > ")
    {
        base = &text[..i];
        from = Some(squash(a));
        to = Some(squash(b));
    }
    Title {
        text: squash(base),
        from,
        to,
    }
}

fn remove_em_markers(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find("<") {
        let tag = &rest[a + 1..];
        let body = tag.strip_prefix('/').unwrap_or(tag);
        let digits = body
            .strip_prefix("EM")
            .map(|d| d.chars().take_while(char::is_ascii_digit).count())
            .unwrap_or(0);
        let close = body
            .strip_prefix("EM")
            .and_then(|d| d[digits..].strip_prefix('>'));
        out.push_str(&rest[..a]);
        match close {
            Some(after) if digits > 0 => {
                out.push(' ');
                rest = after;
            }
            _ => {
                out.push('<');
                rest = &rest[a + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn remove_between(text: &str, open: &str, close: &str) -> String {
    let mut out = text.to_string();
    while let (Some(a), Some(b)) = (out.find(open), out.find(close)) {
        if b < a {
            break;
        }
        out.replace_range(a..b + close.len(), " ");
    }
    out
}

fn remove_rep_tags(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find('[') {
        let Some(len) = rest[a..].find(']') else {
            break;
        };
        let inner = &rest[a + 1..a + len];
        let is_rep = inner.strip_suffix(" Rep").is_some_and(|n| {
            n.trim_start_matches(['+', '-'])
                .chars()
                .all(|c| c.is_ascii_digit())
        });
        out.push_str(&rest[..a]);
        if !is_rep {
            out.push_str(&rest[a..=a + len]);
        }
        rest = &rest[a + len + 1..];
    }
    out.push_str(rest);
    out
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads one objective line, such as telemetry's `current_objective.text`.
pub fn parse_objective(text: &str) -> Option<ParsedItem> {
    match read_line(&fix_line(text))? {
        Line::Deliver(item) => Some(item),
        Line::Collect { .. } => None,
    }
}

/// Reads a contract page: every deliver line, the collect line that names each item's pickup,
/// and the largest box. A collect line fills the nearest deliver line of its commodity that has
/// no pickup yet, looking back first. The same item, pickup and destination is kept once.
pub fn parse_page(text: &str) -> ParsedPage {
    let mut page = ParsedPage::default();
    let lines = join_wrapped(text);
    let mut collects: Vec<(usize, String, String)> = Vec::new();
    for line in &lines {
        match read_line(line) {
            Some(Line::Deliver(item)) => page.items.push(item),
            Some(Line::Collect { commodity, place }) => {
                collects.push((page.items.len(), commodity, place))
            }
            None => {}
        }
        if page.largest_box.is_none() && page.checks.is_empty() {
            read_largest_box(line, &mut page);
        }
    }
    for (at, commodity, place) in collects {
        let free = |i: &usize| {
            page.items[*i].pickup.is_none()
                && page.items[*i].commodity.eq_ignore_ascii_case(&commodity)
        };
        let before = (0..at).rev().find(free);
        let target = before.or_else(|| (at..page.items.len()).find(free));
        match target {
            Some(i) => page.items[i].pickup = Some(place),
            None => page.items.push(ParsedItem {
                commodity,
                done: None,
                total: None,
                pickup: Some(place),
                destination: None,
                destination_system: None,
                checks: Vec::new(),
            }),
        }
    }
    let mut seen: Vec<ParsedItem> = Vec::new();
    for item in page.items {
        let same = |s: &ParsedItem| {
            s.commodity == item.commodity
                && s.pickup == item.pickup
                && s.destination == item.destination
                && s.destination_system == item.destination_system
        };
        if !seen.iter().any(same) {
            seen.push(item);
        }
    }
    page.items = seen;
    page
}

enum Line {
    Deliver(ParsedItem),
    Collect { commodity: String, place: String },
}

fn read_line(line: &str) -> Option<Line> {
    if let Some(rest) = line.strip_prefix("Deliver ") {
        return read_deliver(rest).map(Line::Deliver);
    }
    let rest = line
        .strip_prefix("Collect ")
        .or_else(|| line.strip_prefix("Pick up "))
        .or_else(|| line.strip_prefix("Pick Up "))?;
    let (commodity, place) = rest
        .split_once(" from ")
        .or_else(|| rest.split_once(" From "))
        .or_else(|| rest.split_once(" At "))?;
    Some(Line::Collect {
        commodity: squash(commodity),
        place: place_text(place),
    })
}

fn read_deliver(rest: &str) -> Option<ParsedItem> {
    let mut checks = Vec::new();
    // The addressed form: "<item> to <place>: <done>/<total> [SCU]".
    if let Some((head, amount)) = rest.rsplit_once(':')
        && let Some((done, total)) =
            read_amount(amount.trim().trim_end_matches("SCU").trim(), &mut checks)
    {
        let (commodity, place) = head.split_once(" to ")?;
        return Some(item(commodity, done, total, place, checks));
    }
    // "<done>/<total> SCU of <item> to <place>".
    let (amount, after) = rest.split_once(" SCU of ")?;
    let (done, total) = read_amount(amount, &mut checks)?;
    let (commodity, place) = after.split_once(" to ")?;
    Some(item(commodity, done, total, place, checks))
}

fn item(
    commodity: &str,
    done: Option<u32>,
    total: Option<u32>,
    place: &str,
    checks: Vec<Check>,
) -> ParsedItem {
    let place = place_text(place);
    let system = place
        .strip_suffix(" System")
        .filter(|s| !s.is_empty() && !s.contains(' '))
        .map(str::to_string);
    ParsedItem {
        commodity: squash(commodity),
        done,
        total,
        pickup: None,
        destination: if system.is_some() { None } else { Some(place) },
        destination_system: system,
        checks,
    }
}

/// A place as written, without the sentence's full stop.
fn place_text(place: &str) -> String {
    squash(place.trim().trim_end_matches('.').trim())
}

/// "<done>/<total>", each read as a number or marked for checking.
fn read_amount(text: &str, checks: &mut Vec<Check>) -> Option<(Option<u32>, Option<u32>)> {
    let (a, b) = text.trim().split_once('/')?;
    let done = read_number(a.trim(), Field::Done, checks)?;
    let total = read_number(b.trim(), Field::Total, checks)?;
    Some((done, total))
}

/// A number from text read off the screen. "O" is 0; "S" could be 5 or 8, so the number is left
/// unread and marked. Returns None when the text is not a number at all.
fn read_number(text: &str, field: Field, checks: &mut Vec<Check>) -> Option<Option<u32>> {
    if text.is_empty()
        || !text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'O' | 'o' | 'S' | 's'))
    {
        return None;
    }
    if text.chars().any(|c| matches!(c, 'S' | 's')) {
        checks.push(Check {
            field,
            read: text.to_string(),
        });
        return Some(None);
    }
    let digits: String = text
        .chars()
        .map(|c| if matches!(c, 'O' | 'o') { '0' } else { c })
        .collect();
    Some(digits.parse().ok())
}

fn read_largest_box(line: &str, page: &mut ParsedPage) {
    let words: Vec<&str> = line.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        let n = if *w == "up" && words.get(i + 1) == Some(&"to") && words.get(i + 3) == Some(&"SCU")
        {
            words.get(i + 2)
        } else if words.get(i + 1) == Some(&"SCU")
            && words.get(i + 2) == Some(&"or")
            && words.get(i + 3).is_some_and(|s| s.starts_with("smaller"))
        {
            Some(w)
        } else {
            None
        };
        let Some(n) = n else { continue };
        let mut checks = Vec::new();
        match read_number(n, Field::LargestBox, &mut checks) {
            Some(Some(scu)) => match BoxSize::from_scu(scu) {
                Some(size) => page.largest_box = Some(size),
                None => page.checks.push(Check {
                    field: Field::LargestBox,
                    read: n.to_string(),
                }),
            },
            Some(None) => page.checks.extend(checks),
            None => continue,
        }
        return;
    }
}

const STARTS: [&str; 4] = ["Deliver ", "Collect ", "Pick up ", "Pick Up "];

/// Cleans one line read off the screen.
fn fix_line(line: &str) -> String {
    let mut words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
    // A bullet read as a letter or mark before the line's first word.
    if words.len() > 1 && matches!(words[0].as_str(), "O" | "o" | "0" | "•" | "-" | "*" | "·") {
        words.remove(0);
    }
    for w in &mut words {
        let (core, tail) = split_trailing(w);
        if core.eq_ignore_ascii_case("scu") {
            *w = format!("SCU{tail}");
        }
    }
    let mut out = words.join(" ");
    // A full stop read before the amount's colon, or after the amount.
    out = out.replace(".:", ":").replace(" .", "");
    if let Some(stripped) = out.strip_suffix("SCU.") {
        out = format!("{stripped}SCU");
    }
    out
}

fn split_trailing(w: &str) -> (&str, &str) {
    let end = w.trim_end_matches(['.', ',', ':']).len();
    (&w[..end], &w[end..])
}

/// Splits pasted or read text into lines, joining a line that wrapped onto the next.
fn join_wrapped(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = fix_line(raw);
        if line.is_empty() {
            continue;
        }
        let starts = STARTS.iter().any(|s| line.starts_with(s));
        match lines.last_mut() {
            Some(prev) if !starts && is_unfinished(prev) => {
                prev.push(' ');
                prev.push_str(&line);
                *prev = fix_line(prev);
            }
            _ => lines.push(line),
        }
    }
    lines
}

/// An item line that has not reached its end yet: a deliver line before its amount, or a collect
/// line before its full stop.
fn is_unfinished(line: &str) -> bool {
    if line.starts_with("Deliver ") {
        let mut checks = Vec::new();
        let tail = line
            .rsplit_once(':')
            .map(|(_, a)| a.trim().trim_end_matches("SCU").trim());
        let has_amount = tail.is_some_and(|a| read_amount(a, &mut checks).is_some())
            || line.contains(" SCU of ") && line.contains(" to ");
        return !has_amount;
    }
    STARTS[1..].iter().any(|s| line.starts_with(s)) && !line.ends_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_objective() {
        let item =
            parse_objective("Deliver 0/24 SCU of Distilled Spirits to Stanton System").unwrap();
        assert_eq!(item.commodity, "Distilled Spirits");
        assert_eq!((item.done, item.total), (Some(0), Some(24)));
        assert_eq!(item.destination, None);
        assert_eq!(item.destination_system.as_deref(), Some("Stanton"));
        let named =
            parse_objective("Deliver 0/24 SCU of Distilled Spirits to NB Int. Spaceport").unwrap();
        assert_eq!(named.destination.as_deref(), Some("NB Int. Spaceport"));
        assert!(parse_objective("Collect Distilled Spirits from Levski.").is_none());
        assert!(parse_objective("Deliver Shipment").is_none());
    }

    #[test]
    fn addressed_form_with_and_without_scu() {
        let item = parse_objective(
            "Deliver Distilled Spirits to NB Int. Spaceport on microTech: 0/24 SCU",
        )
        .unwrap();
        assert_eq!(
            item.destination.as_deref(),
            Some("NB Int. Spaceport on microTech")
        );
        assert_eq!((item.done, item.total), (Some(0), Some(24)));
        let bare = parse_objective("Deliver Copper to Levski: 3/10 ").unwrap();
        assert_eq!((bare.commodity.as_str(), bare.total), ("Copper", Some(10)));
    }

    #[test]
    fn ocr_fixes() {
        let item =
            parse_objective("O Deliver Party Favors to NB Int. Spaceport on microTech: O/12 scu.")
                .unwrap();
        assert_eq!(item.commodity, "Party Favors");
        assert_eq!((item.done, item.total), (Some(0), Some(12)));
        assert!(item.checks.is_empty());
    }

    #[test]
    fn an_unclear_digit_is_marked_never_guessed() {
        let item =
            parse_objective("Deliver Tungsten to NB Int. Spaceport on microTech: O/S SCU").unwrap();
        assert_eq!(item.done, Some(0));
        assert_eq!(item.total, None);
        assert_eq!(
            item.checks,
            vec![Check {
                field: Field::Total,
                read: "S".into()
            }]
        );
    }

    #[test]
    fn wrapped_lines_are_joined() {
        let page = parse_page(
            "Deliver Audio-Visual Equipment to NB Int.\nSpaceport on microTech: 0/3 SCU\nCollect Audio-Visual Equipment from Port\nTressler.",
        );
        assert_eq!(page.items.len(), 1);
        let item = &page.items[0];
        assert_eq!(
            item.destination.as_deref(),
            Some("NB Int. Spaceport on microTech")
        );
        assert_eq!(item.pickup.as_deref(), Some("Port Tressler"));
    }

    #[test]
    fn largest_box_wordings() {
        assert_eq!(
            parse_page("Cargo containers up to 8 SCU.").largest_box,
            Some(BoxSize::Scu8)
        );
        assert_eq!(
            parse_page("in containers 4 SCU or smaller.").largest_box,
            Some(BoxSize::Scu4)
        );
        let unclear = parse_page("containers up to S SCU");
        assert_eq!(unclear.largest_box, None);
        assert_eq!(unclear.checks[0].field, Field::LargestBox);
    }

    #[test]
    fn titles_lose_mod_tags_and_the_from_to_part() {
        let r = clean_title(
            "Rookie | <EM3>DIRECT</EM3> Small Haul | microTech Logistics Depot S4LD01 > Port Tressler <EM4>[BP]*</EM4>",
        );
        assert_eq!(r.text, "Rookie | DIRECT Small Haul");
        assert_eq!(
            (r.from.as_deref(), r.to.as_deref()),
            (
                Some("microTech Logistics Depot S4LD01"),
                Some("Port Tressler")
            )
        );
        assert_eq!(
            clean_title("Rookie | DIRECT Small Haul | A > B").text,
            r.text,
            "joins the same title without tags"
        );
        let t = clean_title(
            "Cargo Hauling Opportunity with Ling Hauling | Levski > NB Int. Spaceport <EM4>[100 Rep] [BP]</EM4>",
        );
        assert_eq!(t.text, "Cargo Hauling Opportunity with Ling Hauling");
        assert_eq!(t.from.as_deref(), Some("Levski"));
        assert_eq!(t.to.as_deref(), Some("NB Int. Spaceport"));
        let plain = clean_title(
            "Cargo Hauling Opportunity with Ling Hauling | Levski > NB Int. Spaceport [100 Rep] [BP]",
        );
        assert_eq!(plain, t);
        let other = clean_title("Member | Small Haul | from Port Tressler [BP]*");
        assert_eq!(
            other,
            Title {
                text: "Member | Small Haul | from Port Tressler".into(),
                from: None,
                to: None
            }
        );
        assert_eq!(clean_title("Keep [Note] here").text, "Keep [Note] here");
    }
}
