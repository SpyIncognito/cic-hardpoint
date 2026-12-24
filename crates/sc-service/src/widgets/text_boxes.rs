//! A board widget's text box choices: what the widget pane lets a player set on a type's text
//! boxes (spec section 2). Format 3 numbers a type's boxes; a board saved by format 2 names them
//! (title, value), and the page finds a type's first box of that role for such a name.

/// A box's pixels are measured on the type at its own size with cells this big.
pub const CELL: u32 = 48;
pub const MAX_BOXES: usize = 16;
/// A player's text for a box, in characters.
pub const MAX_TEXT: usize = 40;
/// Font sizes, in the type's pixels.
pub const SIZE: (f64, f64) = (4.0, 200.0);
/// How far a box may be moved from its anchor, in the type's pixels.
pub const MAX_MOVE: f64 = 200.0;

/// A box id: format 3's number (1 to 99), or format 2's name (a letter, then letters, digits,
/// `-` or `_`, up to 32).
pub fn is_box_id(s: &str) -> bool {
    let number =
        (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) && !s.starts_with('0');
    let name = (1..=32).contains(&s.len())
        && s.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    number || name
}

pub fn is_font_size(x: f64) -> bool {
    (SIZE.0..=SIZE.1).contains(&x)
}

/// A theme font role: lower-case letters, digits or `-`, starting with a letter, up to 24.
pub fn is_font_role(s: &str) -> bool {
    (1..=24).contains(&s.len())
        && s.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
