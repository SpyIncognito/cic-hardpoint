//! The two choices every participant makes (plan section 0):
//!
//! 1. What I send: [`SendConsent`], field by field, applied in the sender's own app before
//!    anything leaves it. A field not chosen is never transmitted.
//! 2. What I see: [`Subscription`], the viewer's chosen fields, which also travels to senders so
//!    they send less.
//!
//! A sender sends the intersection: fields it consents to that some viewer asked for.
//!
//! Both carry values outside [`FIELDS`] (a card's extras) by id the same way, in their own
//! `extra` list (fleet-proto 0.7.0), at most [`MAX_EXTRAS`] of them. Which ids a sender may offer
//! is the sender's catalog's business (its `shareable` key); this crate only carries them.

use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::card::{Card, Consent, FIELDS, FieldDef, MAX_EXTRAS, Sharing, field_def, is_extra_id};

/// A set of known field ids. Unknown ids are left out on reading.
fn read_ids<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<&'static str>, D::Error> {
    let ids = Vec::<String>::deserialize(d)?;
    Ok(ids
        .iter()
        .filter_map(|id| field_def(id))
        .map(|f| f.id)
        .collect())
}

/// Written in [`FIELDS`] order.
fn write_ids<S: Serializer>(ids: &BTreeSet<&'static str>, s: S) -> Result<S::Ok, S::Error> {
    let ordered: Vec<&str> = FIELDS
        .iter()
        .filter(|f| ids.contains(f.id))
        .map(|f| f.id)
        .collect();
    ordered.serialize(s)
}

/// The extra ids a subscription may ask for: every viewer of a sender together, each asking
/// for up to [`MAX_EXTRAS`]. Well within one frame.
pub const MAX_ASKED: usize = 4 * MAX_EXTRAS;

/// Ticked extras: well-formed ids only, the first [`MAX_EXTRAS`] in id order.
fn read_ticked<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<String>, D::Error> {
    let ids = Vec::<String>::deserialize(d)?;
    Ok(capped(
        ids.into_iter().filter(|id| is_extra_id(id)),
        MAX_EXTRAS,
    ))
}

/// Asked-for extras: well-formed ids only, the first [`MAX_ASKED`] in id order.
fn read_asked<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<String>, D::Error> {
    let ids = Vec::<String>::deserialize(d)?;
    Ok(capped(
        ids.into_iter().filter(|id| is_extra_id(id)),
        MAX_ASKED,
    ))
}

fn capped(ids: impl IntoIterator<Item = String>, max: usize) -> BTreeSet<String> {
    let all: BTreeSet<String> = ids.into_iter().collect();
    all.into_iter().take(max).collect()
}

/// The fields a sender agrees to send. Nothing is sent until turned on. Ship and character
/// status stay as consent groups ([`SendConsent::group`]), refined to single fields. The card's
/// `state` (UP, DOWNED, ...) goes with any character field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendConsent {
    #[serde(serialize_with = "write_ids", deserialize_with = "read_ids")]
    fields: BTreeSet<&'static str>,
    /// Extras ticked, by id.
    #[serde(
        default,
        skip_serializing_if = "BTreeSet::is_empty",
        deserialize_with = "read_ticked"
    )]
    extra: BTreeSet<String>,
}

impl SendConsent {
    pub fn none() -> Self {
        Self::default()
    }

    /// Every field of the groups `sharing` turns on.
    pub fn groups(sharing: Sharing) -> Self {
        Self {
            fields: FIELDS
                .iter()
                .filter(|f| sharing.allows(f.consent))
                .map(|f| f.id)
                .collect(),
            extra: BTreeSet::new(),
        }
    }

    /// Turn a whole group on or off.
    pub fn group(&mut self, consent: Consent, on: bool) {
        for f in FIELDS.iter().filter(|f| f.consent == consent) {
            self.set(f.id, on);
        }
    }

    /// Turn one field or extra on or off. False for an id that is neither, or an extra past
    /// [`MAX_EXTRAS`].
    pub fn set(&mut self, id: &str, on: bool) -> bool {
        if let Some(def) = field_def(id) {
            if on {
                self.fields.insert(def.id);
            } else {
                self.fields.remove(def.id);
            }
            return true;
        }
        if !is_extra_id(id) {
            return false;
        }
        if !on {
            self.extra.remove(id);
            return true;
        }
        if self.extra.len() >= MAX_EXTRAS && !self.extra.contains(id) {
            return false;
        }
        self.extra.insert(id.to_owned());
        true
    }

    pub fn allows(&self, id: &str) -> bool {
        self.fields.contains(id) || self.extra.contains(id)
    }

    /// The extras ticked, in id order.
    pub fn extra(&self) -> impl Iterator<Item = &str> + '_ {
        self.extra.iter().map(String::as_str)
    }

    /// The groups this consent sends anything of, as the card states them.
    pub fn sharing(&self) -> Sharing {
        let any = |c| FIELDS.iter().any(|f| f.consent == c && self.allows(f.id));
        Sharing {
            ship: any(Consent::Ship),
            character: any(Consent::Character),
            detail: any(Consent::Detail),
            location: any(Consent::Location),
        }
    }
}

/// The fields a viewer asks for. A field not asked for is not sent to them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    #[serde(serialize_with = "write_ids", deserialize_with = "read_ids")]
    pub fields: BTreeSet<&'static str>,
    /// Extras asked for, by id.
    #[serde(
        default,
        skip_serializing_if = "BTreeSet::is_empty",
        deserialize_with = "read_asked"
    )]
    pub extra: BTreeSet<String>,
}

impl Subscription {
    /// Known field ids as fields, other well-formed ids as extras; the rest left out.
    pub fn of<'a>(ids: impl IntoIterator<Item = &'a str>) -> Self {
        let mut fields = BTreeSet::new();
        let mut extra = Vec::new();
        for id in ids {
            match field_def(id) {
                Some(f) => {
                    fields.insert(f.id);
                }
                None if is_extra_id(id) => extra.push(id.to_owned()),
                None => {}
            }
        }
        Self {
            fields,
            extra: capped(extra, MAX_ASKED),
        }
    }

    pub fn wants(&self, id: &str) -> bool {
        self.fields.contains(id) || self.extra.contains(id)
    }

    /// Every field and extra either subscription asks for, for a sender with several viewers.
    /// Nothing is cut: past [`MAX_ASKED`], [`Subscription::over`] says how many, and the one who
    /// sends it chooses what to leave out.
    pub fn union(&self, other: &Self) -> Self {
        Self {
            fields: self.fields.union(&other.fields).copied().collect(),
            extra: self.extra.union(&other.extra).cloned().collect(),
        }
    }

    /// How many extras past [`MAX_ASKED`] this asks for: those a reader leaves out.
    pub fn over(&self) -> usize {
        self.extra.len().saturating_sub(MAX_ASKED)
    }

    /// Within [`MAX_ASKED`]: the first ids in id order are kept. Returns how many were cut.
    pub fn cap(&mut self) -> usize {
        let over = self.over();
        if over > 0 {
            self.extra = capped(std::mem::take(&mut self.extra), MAX_ASKED);
        }
        over
    }
}

/// The fields a sender may put on a card, in display order: consented to and wanted.
pub fn sendable<'a>(
    consent: &'a SendConsent,
    wanted: impl Fn(&str) -> bool + 'a,
) -> impl Iterator<Item = &'static FieldDef> + 'a {
    FIELDS
        .iter()
        .filter(move |f| consent.allows(f.id) && wanted(f.id))
}

/// The extras a sender may put on a card, in id order: ticked and wanted.
pub fn sendable_extra<'a>(
    consent: &'a SendConsent,
    wanted: impl Fn(&str) -> bool + 'a,
) -> impl Iterator<Item = &'a str> + 'a {
    consent.extra().filter(move |id| wanted(id))
}

/// The last guard before a card leaves the sender: drops every field and extra outside the
/// consent and the subscription, and the state without character consent, and states the
/// sharing it carries.
pub fn filter_card(card: &mut Card, consent: &SendConsent, subscription: &Subscription) {
    card.fields
        .retain(|id| consent.allows(id) && subscription.wants(id));
    card.extra
        .retain(|id| consent.allows(id) && subscription.wants(id));
    card.sharing = consent.sharing();
    if !card.sharing.character {
        card.state = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{CARD_SCHEMA, Extra, ExtraValue, Extras, FieldValue, Fields, Life, Tone};

    #[test]
    fn consent_is_per_field_within_groups() {
        let mut c = SendConsent::none();
        assert_eq!(c.sharing(), Sharing::default());
        c.set("char.health", true);
        assert!(c.allows("char.health"));
        assert!(!c.allows("char.oxygen"));
        assert_eq!(
            c.sharing(),
            Sharing {
                character: true,
                ..Sharing::default()
            }
        );
        assert!(!c.set("Char Secret!", true));
        c.group(Consent::Ship, true);
        assert!(c.allows("ship.hull") && c.allows("ship.name"));
        c.group(Consent::Ship, false);
        assert!(!c.allows("ship.hull"));
        assert_eq!(SendConsent::groups(Sharing::ALL).sharing(), Sharing::ALL);
    }

    #[test]
    fn a_sender_sends_the_intersection() {
        let mut c = SendConsent::none();
        c.set("ship.hull", true);
        c.set("ship.name", true);
        let s = Subscription::of(["ship.hull", "char.health"]);
        let ids: Vec<_> = sendable(&c, |id| s.wants(id)).map(|f| f.id).collect();
        assert_eq!(ids, ["ship.hull"]);
    }

    #[test]
    fn filter_card_drops_what_is_not_consented_or_wanted() {
        let mut card = Card {
            schema: CARD_SCHEMA,
            member: "m".to_owned(),
            handle: "M".to_owned(),
            sharing: Sharing::ALL,
            state: Some(Life::Downed),
            fields: Fields(vec![
                ("ship.name", FieldValue::text("x", Tone::Info)),
                ("ship.hull", FieldValue::text("x", Tone::Info)),
                ("char.health", FieldValue::text("x", Tone::Info)),
            ]),
            source: None,
            extra: Extras::new([
                Extra::new("actor.heart_rate", ExtraValue::Number(72.0)),
                Extra::new("actor.thirst", ExtraValue::Number(0.4)),
                Extra::new("game.ping", ExtraValue::Number(30.0)),
            ]),
        };
        let mut c = SendConsent::none();
        c.group(Consent::Ship, true);
        c.set("actor.heart_rate", true);
        c.set("actor.thirst", true);
        filter_card(
            &mut card,
            &c,
            &Subscription::of(["ship.hull", "char.health", "actor.heart_rate", "game.ping"]),
        );
        assert_eq!(card.fields.ids().collect::<Vec<_>>(), ["ship.hull"]);
        assert_eq!(
            card.extra.ids().collect::<Vec<_>>(),
            ["actor.heart_rate"],
            "thirst is not wanted, ping not ticked"
        );
        assert_eq!(card.state, None);
        assert!(card.check().is_ok());
    }

    #[test]
    fn consent_and_subscriptions_read_known_ids_only() {
        let s: Subscription =
            serde_json::from_str(r#"{"fields":["char.health","nope","ship.name"]}"#).unwrap();
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"fields":["ship.name","char.health"]}"#
        );
        let c: SendConsent = serde_json::from_str(r#"{"fields":["ship.hull"]}"#).unwrap();
        assert!(c.allows("ship.hull"));
        let u = s.union(&Subscription::of(["ship.hull"]));
        assert_eq!(u.fields.len(), 3);
    }

    #[test]
    fn extras_are_ticked_and_asked_for_by_id_like_fields() {
        let mut c = SendConsent::none();
        assert!(c.set("actor.heart_rate", true));
        assert!(c.allows("actor.heart_rate"));
        assert_eq!(c.sharing(), Sharing::default(), "an extra is in no group");
        assert_eq!(
            serde_json::to_string(&c).unwrap(),
            r#"{"fields":[],"extra":["actor.heart_rate"]}"#
        );
        let back: SendConsent = serde_json::from_str(
            r#"{"fields":[],"extra":["actor.heart_rate","Bad!","ship.hull"]}"#,
        )
        .unwrap();
        assert_eq!(
            back, c,
            "a fixed id is never an extra, a bad one is left out"
        );
        assert!(c.set("actor.heart_rate", false));
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"fields":[]}"#);

        let s = Subscription::of(["char.health", "actor.heart_rate", "Bad!"]);
        assert!(s.wants("actor.heart_rate") && s.wants("char.health") && !s.wants("Bad!"));
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"fields":["char.health"],"extra":["actor.heart_rate"]}"#
        );
        let old: Subscription = serde_json::from_str(r#"{"fields":["char.health"]}"#).unwrap();
        assert!(old.extra.is_empty(), "an older viewer asks for no extras");
        assert_eq!(old.union(&s).extra.len(), 1);
        assert_eq!(
            sendable_extra(&back, |id| s.wants(id)).collect::<Vec<_>>(),
            ["actor.heart_rate"]
        );
    }

    #[test]
    fn extras_in_consent_and_subscriptions_are_capped() {
        let ids: Vec<String> = (0..MAX_EXTRAS + 5).map(|i| format!("v.n{i:03}")).collect();
        let mut c = SendConsent::none();
        let taken = ids.iter().filter(|id| c.set(id, true)).count();
        assert_eq!(taken, MAX_EXTRAS);
        let text = serde_json::json!({ "fields": [], "extra": ids }).to_string();
        let read: SendConsent = serde_json::from_str(&text).unwrap();
        assert_eq!(read.extra().count(), MAX_EXTRAS);

        let asked: Vec<String> = (0..MAX_ASKED + 5).map(|i| format!("v.n{i:03}")).collect();
        let s = Subscription::of(asked.iter().map(String::as_str));
        assert_eq!(s.extra.len(), MAX_ASKED);
        let text = serde_json::json!({ "fields": [], "extra": asked }).to_string();
        let read: Subscription = serde_json::from_str(&text).unwrap();
        assert_eq!(read.extra.len(), MAX_ASKED);
    }

    #[test]
    fn a_union_of_viewers_keeps_every_id_and_says_how_many_are_past_the_cap() {
        let half = |from: usize| {
            Subscription::of(
                (from..from + MAX_ASKED / 2 + 3)
                    .map(|i| format!("v.n{i:04}"))
                    .collect::<Vec<_>>()
                    .iter()
                    .map(String::as_str),
            )
        };
        let mut all = half(0).union(&half(MAX_ASKED / 2 + 3));
        assert_eq!(
            all.extra.len(),
            MAX_ASKED + 6,
            "a later viewer's ids are kept"
        );
        assert!(all.wants(&format!("v.n{:04}", MAX_ASKED + 5)));
        assert_eq!(all.over(), 6);
        assert_eq!(all.cap(), 6);
        assert_eq!(all.extra.len(), MAX_ASKED);
        assert_eq!(all.over(), 0);
    }
}
