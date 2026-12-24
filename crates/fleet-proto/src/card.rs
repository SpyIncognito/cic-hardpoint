//! The fleet card: what one member shares. Its fields, their consent groups, and the values a
//! viewer draws. Building a card from game state is the app's job; this is only the shape.

use std::fmt;

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Bumped when a card's shape changes in a way an older viewer would misread.
pub const CARD_SCHEMA: u32 = 1;
/// A member id is 1 to 64 of `A-Z a-z 0-9 _ -`: the CIC account's user id on a relay, the key's
/// text form peer to peer.
pub const MAX_MEMBER_ID: usize = 64;
/// A handle is 1 to 40 characters of plain text.
pub const MAX_HANDLE: usize = 40;
/// A card's `extra` part carries at most this many values; past it, the first ones are kept and
/// the rest dropped and counted. A full card at the longest text still fits one frame.
pub const MAX_EXTRAS: usize = 96;
/// An extra's id: 1 to 64 of `a-z 0-9 _ . -`, never a [`FIELDS`] id.
pub const MAX_EXTRA_ID: usize = 64;
/// A text extra's value: plain text, at most this many characters.
pub const MAX_EXTRA_TEXT: usize = 80;
/// A fixed field's text, and a row's text, at most this many characters; longer is clipped to
/// end in "…" on writing and on reading, never refused. The longest the app shows today: a
/// place's addressed name, 59 (data/places/surface-places.json); a ship name 40 (the user's
/// own, and the longest class name, 39, in data/cargo-grids.json); the caution list 44.
pub const MAX_FIELD_TEXT: usize = 72;
/// A row's label, at most this many characters: the longest place id is 57
/// (data/places/surface-places.json), a telemetry place id 41 (systems.json).
pub const MAX_ROW_LABEL: usize = 64;
/// Shield faces kept, the first ones: a ship reports 4.
pub const MAX_SHIELD_FACES: usize = 8;
/// Power rows kept, the first ones: the app sends 9.
pub const MAX_POWER_ROWS: usize = 12;
/// Location levels kept, the most exact (the last): the deepest place is 4 levels below its
/// system (data/places/systems.json and surface-places.json).
pub const MAX_LOCATION_LEVELS: usize = 8;
// The card at every cap above is 63,454 bytes, 2,082 under the 64 KiB frame: a new field or a
// raised cap must rerun a_card_far_over_every_cap_is_written_to_fit_one_frame_and_reads_back.

/// Text of at most `max` characters, cut on a character boundary to end in "…".
pub fn clip_text(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

/// The consent groups a sender's fields belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Consent {
    /// Ship status: name, mode, shields, hull, fuel, cautions, weapons, in a ship or not.
    Ship,
    /// Character status: health, oxygen, on foot or seated, and the UP/DOWNED/DEAD state.
    Character,
    /// The detail view: shield faces, power, speed and altitude. Sent only while a viewer has
    /// that member's detail open.
    Detail,
    /// Where the member is: the game's place names, system down to the area (0.5.0). No
    /// coordinates: the game sends none. Off unless the member turns it on.
    Location,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FieldDef {
    pub id: &'static str,
    pub label: &'static str,
    pub consent: Consent,
}

const fn field(id: &'static str, label: &'static str, consent: Consent) -> FieldDef {
    FieldDef { id, label, consent }
}

/// Every field a card can carry, in display order.
pub const FIELDS: &[FieldDef] = &[
    field("ship.name", "Ship", Consent::Ship),
    field("ship.class", "Ship class", Consent::Ship),
    field("ship.mode", "Master mode", Consent::Ship),
    field("ship.shields", "Shields", Consent::Ship),
    field("ship.hull", "Hull", Consent::Ship),
    field("ship.fuel", "Hydrogen fuel", Consent::Ship),
    field("ship.quantum", "Quantum fuel", Consent::Ship),
    field("ship.cautions", "Cautions", Consent::Ship),
    field("ship.weapons", "Weapons ready", Consent::Ship),
    field("ship.aboard", "In a ship", Consent::Ship),
    field("ship.crew_role", "Crew role", Consent::Ship),
    field("ship.seat", "Seat", Consent::Ship),
    field("char.health", "Health", Consent::Character),
    field("char.oxygen", "Oxygen", Consent::Character),
    field("char.activity", "On foot or seated", Consent::Character),
    field("detail.shield_faces", "Shield faces", Consent::Detail),
    field("detail.power", "Power", Consent::Detail),
    field("detail.speed", "Speed", Consent::Detail),
    field("detail.altitude", "Altitude", Consent::Detail),
    field("location.place", "Location", Consent::Location),
];

pub fn field_def(id: &str) -> Option<&'static FieldDef> {
    FIELDS.iter().find(|f| f.id == id)
}

fn field_index(id: &str) -> usize {
    FIELDS.iter().position(|f| f.id == id).unwrap_or(usize::MAX)
}

/// Fields a viewer can choose for the cards they see; detail fields come with the detail view.
pub fn card_fields() -> impl Iterator<Item = &'static FieldDef> {
    FIELDS.iter().filter(|f| f.consent != Consent::Detail)
}

pub fn detail_fields() -> impl Iterator<Item = &'static FieldDef> {
    FIELDS.iter().filter(|f| f.consent == Consent::Detail)
}

pub fn is_member_id(s: &str) -> bool {
    (1..=MAX_MEMBER_ID).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The prefix of a relay-authored ship card's member: `ship:<unit id>`, outside the member space.
pub const SHIP_CARD_PREFIX: &str = "ship:";

pub fn ship_card_id(unit: &str) -> String {
    format!("{SHIP_CARD_PREFIX}{unit}")
}

/// The unit id of a ship card's member, `None` for a member's own card.
pub fn ship_card_unit(member: &str) -> Option<&str> {
    member
        .strip_prefix(SHIP_CARD_PREFIX)
        .filter(|u| crate::structure::is_id(u))
}

/// The id of a value outside [`FIELDS`]: a catalog value id such as `actor.heart_rate`.
pub fn is_extra_id(s: &str) -> bool {
    (1..=MAX_EXTRA_ID).contains(&s.len())
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-')
        })
        && field_def(s).is_none()
}

/// Plain text of at most `max` characters: no control characters. A viewer draws it as text,
/// never as markup.
fn is_plain(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(char::is_control)
}

/// A character that changes the direction text is drawn in (U+202A to U+202E, U+2066 to
/// U+2069): it could make a received value read as something else.
pub fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Received text without control characters or direction marks.
pub fn strip_text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !is_direction_mark(*c))
        .collect()
}

pub fn is_handle(s: &str) -> bool {
    (1..=MAX_HANDLE).contains(&s.chars().count())
        && !s.chars().any(|c| c.is_control() || c == '<' || c == '>')
}

/// Which consent groups a card carries fields of. A group is on when the sender sends at least
/// one of its fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sharing {
    pub ship: bool,
    pub character: bool,
    pub detail: bool,
    /// Left out when off, so a card without location reads as it did before 0.5.0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub location: bool,
}

impl Sharing {
    pub const ALL: Self = Self {
        ship: true,
        character: true,
        detail: true,
        location: true,
    };

    pub fn allows(self, consent: Consent) -> bool {
        match consent {
            Consent::Ship => self.ship,
            Consent::Character => self.character,
            Consent::Detail => self.detail,
            Consent::Location => self.location,
        }
    }
}

/// The member's own state, as the sender's app tracks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Life {
    Up,
    Downed,
    Dead,
    Respawned,
}

/// How a value reads at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Ok,
    Warn,
    Bad,
    Off,
    Info,
    Unknown,
}

/// One row of a list field, such as one shield face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub label: String,
    pub text: String,
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
}

/// One field's value: text as the viewer shows it, a tone, a 0..1 fraction for a bar, and rows
/// for the list fields of the detail view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldValue {
    pub text: String,
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<Reading>>,
}

impl FieldValue {
    /// Within the caps for field `id`: its text and rows' text and labels without control
    /// characters or direction marks (so none is escaped past four bytes) and clipped, and its rows
    /// cut to the field's count, keeping the first, or for location the most exact.
    pub fn clipped(&self, id: &str) -> Self {
        let items = self.items.as_ref().map(|rows| {
            let keep = match id {
                "detail.shield_faces" => MAX_SHIELD_FACES,
                "detail.power" => MAX_POWER_ROWS,
                _ => MAX_LOCATION_LEVELS,
            };
            let from = if id == "location.place" {
                rows.len().saturating_sub(keep)
            } else {
                0
            };
            rows.iter()
                .skip(from)
                .take(keep)
                .map(|r| Reading {
                    label: clip_text(&strip_text(&r.label), MAX_ROW_LABEL),
                    text: clip_text(&strip_text(&r.text), MAX_FIELD_TEXT),
                    tone: r.tone,
                    fraction: r.fraction,
                })
                .collect()
        });
        Self {
            text: clip_text(&strip_text(&self.text), MAX_FIELD_TEXT),
            tone: self.tone,
            fraction: self.fraction,
            items,
        }
    }

    pub fn text(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
            fraction: None,
            items: None,
        }
    }
}

/// Fields by id, in [`FIELDS`] order. On reading, unknown ids are left out (a newer sender may
/// know more fields) and a repeated id keeps its last value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields(pub Vec<(&'static str, FieldValue)>);

impl Fields {
    pub fn get(&self, id: &str) -> Option<&FieldValue> {
        self.0.iter().find(|(f, _)| *f == id).map(|(_, v)| v)
    }

    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.iter().map(|(id, _)| *id)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&'static str) -> bool) {
        self.0.retain(|(id, _)| keep(id));
    }
}

impl Serialize for Fields {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for (id, value) in &self.0 {
            map.serialize_entry(id, &value.clipped(id))?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct FieldsVisitor;

        impl<'de> Visitor<'de> for FieldsVisitor {
            type Value = Fields;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map of field ids to values")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
                let mut fields: Vec<(&'static str, FieldValue)> = Vec::new();
                while let Some(id) = map.next_key::<String>()? {
                    let Some(def) = field_def(&id) else {
                        map.next_value::<de::IgnoredAny>()?;
                        continue;
                    };
                    let value = map.next_value::<FieldValue>()?.clipped(def.id);
                    fields.retain(|(f, _)| *f != def.id);
                    fields.push((def.id, value));
                }
                fields.sort_by_key(|(id, _)| field_index(id));
                Ok(Fields(fields))
            }
        }

        d.deserialize_map(FieldsVisitor)
    }
}

/// An extra's value as the sender's telemetry has it: a number, a flag or short plain text.
/// The receiver's own catalog entry for the same id gives its name, unit and look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ExtraValue {
    Flag(bool),
    Number(f64),
    Text(String),
}

impl ExtraValue {
    /// A finite number, or text that is plain and no longer than [`MAX_EXTRA_TEXT`].
    pub fn fits(&self) -> bool {
        match self {
            Self::Flag(_) => true,
            Self::Number(n) => n.is_finite(),
            Self::Text(t) => is_plain(t, MAX_EXTRA_TEXT),
        }
    }
}

/// One value outside [`FIELDS`], shared by its catalog id. A viewer takes it only when its own
/// catalog defines the same id, and draws it through that definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extra {
    pub id: String,
    pub value: ExtraValue,
}

impl Extra {
    pub fn new(id: impl Into<String>, value: ExtraValue) -> Self {
        Self {
            id: id.into(),
            value,
        }
    }

    /// Within the caps: an extra id and a value that fits.
    pub fn fits(&self) -> bool {
        is_extra_id(&self.id) && self.value.fits()
    }
}

/// A card's extras, always within the caps: [`Extras::new`] and reading apply them, so a card
/// is written and read the same way. Text loses control characters and direction marks; an
/// extra still over a cap is dropped; past [`MAX_EXTRAS`] the first ones are kept. `dropped`
/// counts what was left out, for the note a viewer shows; it is never sent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    items: Vec<Extra>,
    dropped: usize,
}

impl Extras {
    /// The extras that fit, a repeated id keeping its last value, sorted by id.
    pub fn new(items: impl IntoIterator<Item = Extra>) -> Self {
        let mut out = Self::default();
        for mut extra in items {
            if let ExtraValue::Text(t) = &mut extra.value {
                *t = strip_text(t);
            }
            if !extra.fits() {
                out.dropped += 1;
                continue;
            }
            if let Some(i) = out.items.iter().position(|e| e.id == extra.id) {
                out.items.remove(i);
            }
            out.items.push(extra);
        }
        if out.items.len() > MAX_EXTRAS {
            out.dropped += out.items.len() - MAX_EXTRAS;
            out.items.truncate(MAX_EXTRAS);
        }
        out.items.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    pub fn items(&self) -> &[Extra] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&Extra> {
        self.items.iter().find(|e| e.id == id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.items.iter().map(|e| e.id.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// How many were left out over the caps, on building or reading these.
    pub fn dropped(&self) -> usize {
        self.dropped
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.items.retain(|e| keep(&e.id));
    }
}

impl Serialize for Extras {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.items.serialize(s)
    }
}

/// Lenient: an entry that is not an extra, or a part that is not a list, is dropped and counted,
/// never a reason to refuse the card.
impl<'de> Deserialize<'de> for Extras {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(d)?;
        let serde_json::Value::Array(list) = raw else {
            return Ok(Self {
                items: Vec::new(),
                dropped: usize::from(!raw.is_null()),
            });
        };
        let mut unreadable = 0;
        let items: Vec<Extra> = list
            .into_iter()
            .filter_map(|v| {
                let e = serde_json::from_value(v).ok();
                unreadable += usize::from(e.is_none());
                e
            })
            .collect();
        let mut extras = Self::new(items);
        extras.dropped += unreadable;
        Ok(extras)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub schema: u32,
    /// The member id ([`is_member_id`]), stable unlike the handle. A sender writes its key's text
    /// form; a relay rewrites it to the account's user id. `ship:<unit id>` on a ship card.
    pub member: String,
    /// The name the member chose for their card; a ship card's is the ship's name.
    pub handle: String,
    pub sharing: Sharing,
    /// Only with character sharing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Life>,
    pub fields: Fields,
    /// Ship cards only: where its fields come from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::ship::ShipSource>,
    /// Values outside [`FIELDS`], each sent only when the sender ticked it and a viewer asked
    /// for it (fleet-proto 0.7.0). A reader that predates it ignores the key.
    #[serde(default, skip_serializing_if = "Extras::is_empty")]
    pub extra: Extras,
}

impl Card {
    /// The ship unit this is the ship card of.
    pub fn ship_unit(&self) -> Option<&str> {
        ship_card_unit(&self.member)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CardProblem {
    #[error("card schema {0} is newer than {CARD_SCHEMA}")]
    NewerSchema(u32),
    #[error("bad member id")]
    BadMember,
    #[error("bad handle")]
    BadHandle,
    #[error("field {0} is outside what the card says it shares")]
    NotShared(&'static str),
    #[error("state is sent without character sharing")]
    StateNotShared,
    #[error("a source on a card that is not a ship card")]
    SourceNotShip,
    #[error("a ship card carries ship fields only, with a source")]
    BadShipCard,
    #[error("extras on a ship card")]
    ExtrasOnShipCard,
}

impl Card {
    /// Whether a received card is one this side can read, and is consistent with its own
    /// `sharing`.
    pub fn check(&self) -> Result<(), CardProblem> {
        if self.schema > CARD_SCHEMA {
            return Err(CardProblem::NewerSchema(self.schema));
        }
        if self.ship_unit().is_some() {
            let ship_only = !self.sharing.character
                && !self.sharing.detail
                && !self.sharing.location
                && self.state.is_none();
            if !ship_only || self.source.is_none() {
                return Err(CardProblem::BadShipCard);
            }
            if !self.extra.is_empty() {
                return Err(CardProblem::ExtrasOnShipCard);
            }
        } else if !is_member_id(&self.member) {
            return Err(CardProblem::BadMember);
        } else if self.source.is_some() {
            return Err(CardProblem::SourceNotShip);
        }
        if !is_handle(&self.handle) {
            return Err(CardProblem::BadHandle);
        }
        for id in self.fields.ids() {
            let allowed = field_def(id).is_some_and(|d| self.sharing.allows(d.consent));
            if !allowed {
                return Err(CardProblem::NotShared(id));
            }
        }
        if self.state.is_some() && !self.sharing.character {
            return Err(CardProblem::StateNotShared);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card() -> Card {
        Card {
            schema: CARD_SCHEMA,
            member: "m-1".to_owned(),
            handle: "Tester".to_owned(),
            sharing: Sharing {
                ship: true,
                ..Sharing::default()
            },
            state: None,
            fields: Fields(vec![
                ("ship.name", FieldValue::text("Cutter", Tone::Info)),
                ("ship.hull", FieldValue::text("80%", Tone::Ok)),
            ]),
            source: None,
            extra: Extras::default(),
        }
    }

    #[test]
    fn a_card_round_trips_through_json() {
        let c = card();
        let text = serde_json::to_string(&c).unwrap();
        let back: Card = serde_json::from_str(&text).unwrap();
        assert_eq!(back, c);
        assert!(back.check().is_ok());
    }

    #[test]
    fn reading_leaves_out_unknown_fields_and_keeps_display_order() {
        let v = json!({
            "schema": 1, "member": "m-1", "handle": "T", "sharing": { "ship": true, "character": false, "detail": false },
            "fields": {
                "ship.hull": { "text": "1", "tone": "ok" },
                "ship.future": { "text": "x", "tone": "info" },
                "ship.name": { "text": "2", "tone": "info" },
            },
        });
        let c: Card = serde_json::from_value(v).unwrap();
        assert_eq!(
            c.fields.ids().collect::<Vec<_>>(),
            ["ship.name", "ship.hull"]
        );
    }

    #[test]
    fn check_refuses_what_the_card_does_not_share() {
        let mut c = card();
        c.fields
            .0
            .push(("char.health", FieldValue::text("1", Tone::Ok)));
        assert_eq!(c.check(), Err(CardProblem::NotShared("char.health")));

        let mut c = card();
        c.state = Some(Life::Up);
        assert_eq!(c.check(), Err(CardProblem::StateNotShared));

        let mut c = card();
        c.schema = CARD_SCHEMA + 1;
        assert_eq!(c.check(), Err(CardProblem::NewerSchema(CARD_SCHEMA + 1)));

        let mut c = card();
        c.member = "bad id!".to_owned();
        assert_eq!(c.check(), Err(CardProblem::BadMember));

        let mut c = card();
        c.handle = "<b>".to_owned();
        assert_eq!(c.check(), Err(CardProblem::BadHandle));

        let mut c = card();
        c.source = Some(crate::ship::ShipSource::offline());
        assert_eq!(c.check(), Err(CardProblem::SourceNotShip));
    }

    #[test]
    fn ship_cards_have_their_own_id_space_and_ship_fields_only() {
        let mut c = card();
        c.member = ship_card_id("red-1");
        assert_eq!(c.ship_unit(), Some("red-1"));
        assert_eq!(c.check(), Err(CardProblem::BadShipCard));
        c.source = Some(crate::ship::ShipSource::offline());
        assert!(c.check().is_ok());
        c.sharing.character = true;
        assert_eq!(c.check(), Err(CardProblem::BadShipCard));
        assert_eq!(ship_card_unit("ship:Bad!"), None);
        assert_eq!(ship_card_unit("m-1"), None);
        assert!(!is_member_id("ship:red-1"));
    }

    #[test]
    fn location_is_its_own_group_and_an_old_card_reads_without_it() {
        assert_eq!(
            field_def("location.place").map(|f| f.consent),
            Some(Consent::Location)
        );
        assert!(card_fields().any(|f| f.id == "location.place"));
        let old = json!({
            "schema": 1, "member": "m-1", "handle": "T",
            "sharing": { "ship": true, "character": false, "detail": false },
            "fields": { "ship.name": { "text": "2", "tone": "info" } },
        });
        let c: Card = serde_json::from_value(old.clone()).unwrap();
        assert!(!c.sharing.location && c.check().is_ok());
        assert_eq!(serde_json::to_value(&c).unwrap()["sharing"], old["sharing"]);

        let mut c = card();
        c.fields
            .0
            .push(("location.place", FieldValue::text("Orison", Tone::Info)));
        assert_eq!(c.check(), Err(CardProblem::NotShared("location.place")));
        c.sharing.location = true;
        assert!(c.check().is_ok());
    }

    #[test]
    fn an_older_viewer_drops_the_location_field_and_flag() {
        // What a 0.4 viewer knows: the same struct without location. Unknown keys are ignored.
        #[derive(Deserialize)]
        struct OldSharing {
            ship: bool,
        }
        let mut c = card();
        c.sharing.location = true;
        c.fields
            .0
            .push(("location.place", FieldValue::text("Orison", Tone::Info)));
        let text = serde_json::to_value(&c).unwrap();
        let old: OldSharing = serde_json::from_value(text["sharing"].clone()).unwrap();
        assert!(old.ship);
    }

    fn heart(bpm: f64) -> Extra {
        Extra::new("actor.heart_rate", ExtraValue::Number(bpm))
    }

    #[test]
    fn extras_round_trip_and_never_carry_a_fixed_id() {
        let mut c = card();
        c.extra = Extras::new([
            heart(72.0),
            Extra::new("my.armed", ExtraValue::Flag(true)),
            Extra::new("my.mood", ExtraValue::Text("calm".into())),
            Extra::new("ship.hull", ExtraValue::Number(1.0)),
            Extra::new("Bad Id", ExtraValue::Number(1.0)),
        ]);
        assert_eq!(
            c.extra.ids().collect::<Vec<_>>(),
            ["actor.heart_rate", "my.armed", "my.mood"]
        );
        assert_eq!(c.extra.dropped(), 2);
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(
            v["extra"],
            json!([
                { "id": "actor.heart_rate", "value": 72.0 },
                { "id": "my.armed", "value": true },
                { "id": "my.mood", "value": "calm" }
            ])
        );
        let back: Card = serde_json::from_value(v).unwrap();
        assert_eq!(back.extra.get("actor.heart_rate"), Some(&heart(72.0)));
        assert_eq!(back.extra.items(), c.extra.items());
        assert_eq!(back.extra.dropped(), 0, "the note is never sent");
        assert!(back.check().is_ok());
        assert!(
            serde_json::to_value(card()).unwrap().get("extra").is_none(),
            "a card without extras reads as before"
        );
    }

    #[test]
    fn extras_over_a_cap_are_dropped_on_writing_and_on_reading() {
        let long = |n: usize| "x".repeat(n);
        let text = |t: String| ExtraValue::Text(t);
        let built = Extras::new([
            Extra::new("a.text", text(long(MAX_EXTRA_TEXT))),
            Extra::new("a.long_text", text(long(MAX_EXTRA_TEXT + 1))),
            Extra::new(long(MAX_EXTRA_ID + 1), ExtraValue::Number(1.0)),
            Extra::new("a.nan", ExtraValue::Number(f64::NAN)),
            Extra::new("a.inf", ExtraValue::Number(f64::INFINITY)),
        ]);
        assert_eq!(built.ids().collect::<Vec<_>>(), ["a.text"]);
        assert_eq!(built.dropped(), 4);

        let many: Vec<Extra> = (0..MAX_EXTRAS + 3)
            .map(|i| Extra::new(format!("v.n{i:03}"), ExtraValue::Number(1.0)))
            .collect();
        let over = Extras::new(many.clone());
        assert_eq!(over.items(), &many[..MAX_EXTRAS], "the first ones are kept");
        assert_eq!(over.dropped(), 3);

        // A sender that ignores the caps: the reader applies them itself.
        let mut v = serde_json::to_value(card()).unwrap();
        v["extra"] = serde_json::to_value(&many).unwrap();
        let read: Card = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(read.extra.items(), &many[..MAX_EXTRAS]);
        assert_eq!(read.extra.dropped(), 3);
        assert_eq!(read.fields, card().fields, "the fixed fields still arrive");
        v["extra"] = json!([
            { "id": "a.long_text", "value": long(MAX_EXTRA_TEXT + 1) },
            { "id": "a.ok", "value": 1 },
            { "id": "a.object", "value": { "current": 1 } },
            { "id": "a.list", "value": [1, 2] },
            { "id": "a.null", "value": null },
            { "id": "a.old", "name": "Old", "text": "1" },
            "not an extra"
        ]);
        let read: Card = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(read.extra.ids().collect::<Vec<_>>(), ["a.ok"]);
        assert_eq!(read.extra.dropped(), 6);
        v["extra"] = json!({ "not": "a list" });
        let read: Card = serde_json::from_value(v).unwrap();
        assert!(read.extra.is_empty() && read.extra.dropped() == 1);
    }

    #[test]
    fn a_new_reader_reads_an_old_card() {
        // A fleet-proto 0.6 card: no extra key.
        let old = json!({
            "schema": 1, "member": "m-1", "handle": "T",
            "sharing": { "ship": true, "character": false, "detail": false },
            "fields": { "ship.name": { "text": "Cutter", "tone": "info" } },
        });
        let c: Card = serde_json::from_value(old.clone()).unwrap();
        assert!(c.extra.is_empty() && c.extra.dropped() == 0 && c.check().is_ok());
        assert_eq!(serde_json::to_value(&c).unwrap(), old);
    }

    #[test]
    fn a_ship_card_carries_no_extras() {
        let mut c = card();
        c.member = ship_card_id("red-1");
        c.source = Some(crate::ship::ShipSource::offline());
        c.extra = Extras::new([heart(72.0)]);
        assert_eq!(c.check(), Err(CardProblem::ExtrasOnShipCard));
    }

    #[test]
    fn the_new_ship_fields_are_in_the_ship_group() {
        for id in ["ship.crew_role", "ship.seat", "ship.class"] {
            assert_eq!(
                field_def(id).map(|f| f.consent),
                Some(Consent::Ship),
                "{id}"
            );
        }
    }

    #[test]
    fn received_text_loses_control_characters_and_direction_marks() {
        let read = Extras::new([Extra::new(
            "my.mood",
            ExtraValue::Text("ca\u{202E}lm\u{7}\u{2066}!".into()),
        )]);
        assert_eq!(
            read.get("my.mood").unwrap().value,
            ExtraValue::Text("calm!".into())
        );
        assert_eq!(strip_text("a\u{202A}b\u{2069}c\n"), "abc");
        assert_eq!(
            strip_text("Rook \u{00b7} \u{05d0}"),
            "Rook \u{00b7} \u{05d0}"
        );
    }

    /// A card far over every cap: every fixed and detail field, location, state, the longest
    /// handle, and more extras than the cap, all text at four bytes a character.
    fn oversized_card() -> Card {
        let wide = |n: usize| "\u{1F680}".repeat(n);
        let row = |i: usize| Reading {
            label: format!("{i:02}{}", wide(500)),
            text: wide(500),
            tone: Tone::Warn,
            fraction: Some(0.123_456_789_012_345_68),
        };
        let rows = |id: &str| match id {
            "detail.shield_faces" | "detail.power" | "location.place" => {
                Some((0..50).map(row).collect())
            }
            _ => None,
        };
        Card {
            schema: CARD_SCHEMA,
            member: "m".repeat(MAX_MEMBER_ID),
            handle: wide(MAX_HANDLE),
            sharing: Sharing::ALL,
            state: Some(Life::Respawned),
            fields: Fields(
                FIELDS
                    .iter()
                    .map(|f| {
                        let v = FieldValue {
                            text: wide(500),
                            tone: Tone::Unknown,
                            fraction: Some(0.123_456_789_012_345_68),
                            items: rows(f.id),
                        };
                        (f.id, v)
                    })
                    .collect(),
            ),
            source: None,
            extra: Extras::new((0..MAX_EXTRAS + 50).map(|i| {
                let id = format!("v.{i:03}{}", "x".repeat(MAX_EXTRA_ID - 5));
                Extra::new(id, ExtraValue::Text(wide(MAX_EXTRA_TEXT)))
            })),
        }
    }

    #[test]
    fn a_card_far_over_every_cap_is_written_to_fit_one_frame_and_reads_back() {
        use crate::message::{MAX_FRAME_BYTES, Message};
        let c = oversized_card();
        assert!(c.check().is_ok());
        let line = Message::Card { card: c }.encode();
        assert!(line.len() <= MAX_FRAME_BYTES, "{} bytes", line.len());
        let Message::Card { card } = Message::decode(&line).unwrap() else {
            panic!("not a card");
        };
        assert_eq!(card.fields.0.len(), FIELDS.len(), "every field arrives");
        assert_eq!(card.extra.items().len(), MAX_EXTRAS);
        let name = &card.fields.get("ship.name").unwrap().text;
        assert_eq!(name.chars().count(), MAX_FIELD_TEXT);
        assert!(name.ends_with('\u{2026}'));
        let rows = |id| card.fields.get(id).unwrap().items.clone().unwrap();
        assert_eq!(rows("detail.shield_faces").len(), MAX_SHIELD_FACES);
        assert!(rows("detail.shield_faces")[0].label.starts_with("00"));
        assert_eq!(rows("detail.power").len(), MAX_POWER_ROWS);
        let place = rows("location.place");
        assert_eq!(place.len(), MAX_LOCATION_LEVELS);
        assert!(
            place.last().unwrap().label.starts_with("49"),
            "the most exact places kept"
        );
        assert_eq!(place[0].label.chars().count(), MAX_ROW_LABEL);
    }

    #[test]
    fn a_long_text_is_clipped_on_a_character_boundary_never_refused() {
        assert_eq!(clip_text("Cutter", 6), "Cutter");
        assert_eq!(clip_text("Hammerhead", 6), "Hamme\u{2026}");
        assert_eq!(
            clip_text("\u{00e9}\u{00e9}\u{00e9}\u{1F680}\u{1F680}", 4),
            "\u{00e9}\u{00e9}\u{00e9}\u{2026}"
        );
        // An older sender's long place name: the card still arrives, with its other fields.
        let mut v = serde_json::to_value(card()).unwrap();
        v["fields"]["ship.name"]["text"] = json!("x".repeat(500));
        let read: Card = serde_json::from_value(v).unwrap();
        assert_eq!(
            read.fields.get("ship.name").unwrap().text.chars().count(),
            MAX_FIELD_TEXT
        );
        assert_eq!(read.fields.get("ship.hull").unwrap().text, "80%");
        let marked = FieldValue::text("Cut\u{202E}ter\u{0}", Tone::Info).clipped("ship.name");
        assert_eq!(marked.text, "Cutter");
    }

    #[test]
    fn no_text_the_app_shows_today_is_clipped() {
        // The longest real values, from the repo's own data (see the caps' notes).
        for (text, max) in [
            (
                "Technology Support Services on the Admin Center near Orison",
                MAX_FIELD_TEXT,
            ),
            (
                "Crusader A2 Hercules Starlifter Wikelo War Special",
                MAX_FIELD_TEXT,
            ),
            ("Drake Caterpillar Boarded ShatteredBlade", MAX_FIELD_TEXT),
            (
                "PWR WPN THR SHLD COOL QDRV RADR PROX HIT MISL",
                MAX_FIELD_TEXT,
            ),
            ("AsteroidClusterBase_Nyx_Social_Keeger_001", MAX_ROW_LABEL),
            (
                "stanton.microtech.greycat-stanton-iv-production-complex-a",
                MAX_ROW_LABEL,
            ),
        ] {
            assert_eq!(clip_text(text, max), text);
        }
    }
}
