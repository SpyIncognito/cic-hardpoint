//! The text normaliser from `match-rules.md`, applied alike to the game's text and to every name.

/// Case, punctuation, apostrophes and accents ignored; `&` read as "and"; a leading "a", "an",
/// "at", "to" or "the" dropped; "centre" read as "center".
pub fn normalise(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\u{2018}' | '\u{2019}' | '`' | '\'' => {}
            '&' => plain.push_str(" and "),
            c => match unaccent(c) {
                Some(s) => plain.push_str(s),
                None => plain.extend(c.to_lowercase()),
            },
        }
    }
    let words: Vec<String> = plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            if w == "centre" {
                "center".to_string()
            } else {
                w.to_string()
            }
        })
        .collect();
    let start = words
        .iter()
        .take_while(|w| matches!(w.as_str(), "a" | "an" | "at" | "to" | "the"))
        .count();
    words[start..].join(" ")
}

/// The key a place name is joined on: normalised, without a trailing "platform" ("Brushwood
/// Platform" is "Brushwood").
pub fn name_key(text: &str) -> String {
    let n = normalise(strip_status(text).0);
    match n.strip_suffix(" platform") {
        Some(rest) if !rest.is_empty() => rest.to_string(),
        _ => n,
    }
}

/// Splits a trailing status note, such as "[CLOSED]" or "(Offline)", from a name.
pub fn strip_status(text: &str) -> (&str, Option<&str>) {
    let t = text.trim_end();
    let open = match t.chars().last() {
        Some(']') => '[',
        Some(')') => '(',
        _ => return (t, None),
    };
    match t.rfind(open) {
        Some(i) if i > 0 => (t[..i].trim_end(), Some(&t[i + 1..t.len() - 1])),
        _ => (t, None),
    }
}

fn unaccent(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "a",
        'ç' | 'Ç' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
        'ñ' | 'Ñ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u",
        'ý' | 'ÿ' | 'Ý' => "y",
        'ß' => "ss",
        'æ' | 'Æ' => "ae",
        'œ' | 'Œ' => "oe",
        _ => return None,
    })
}

/// The edit distance between two strings, for offering near names.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(ca != *cb));
            diagonal = above;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_punctuation_apostrophes_accents() {
        assert_eq!(normalise("NB Int. Spaceport"), "nb int spaceport");
        assert_eq!(normalise("Scraper’s Turn"), "scrapers turn");
        assert_eq!(normalise("Café Musain"), "cafe musain");
        assert_eq!(normalise("Dudley & Daughters"), "dudley and daughters");
        assert_eq!(
            normalise("Covalex Distribution Centre S1DC06"),
            "covalex distribution center s1dc06"
        );
    }

    #[test]
    fn leading_words_dropped() {
        assert_eq!(
            normalise("to the Shubin outpost on Daymar"),
            "shubin outpost on daymar"
        );
        assert_eq!(normalise("at Levski"), "levski");
        assert_eq!(normalise("an Abandoned Facility"), "abandoned facility");
    }

    #[test]
    fn name_keys_drop_status_and_platform() {
        assert_eq!(name_key("Brushwood Platform"), "brushwood");
        assert_eq!(name_key("Kudre Ore Mine (Closed)"), "kudre ore mine");
        assert_eq!(
            strip_status("HDSF-Adlai [CLOSED]"),
            ("HDSF-Adlai", Some("CLOSED"))
        );
        assert_eq!(strip_status("Levski"), ("Levski", None));
    }

    #[test]
    fn distance() {
        assert_eq!(edit_distance("levski", "levski"), 0);
        assert_eq!(edit_distance("lev5ki", "levski"), 1);
        assert_eq!(edit_distance("", "abc"), 3);
    }
}
