//! Crew sharing (fleet-proto 0.5.0, the `crew` capability): a shared ship's plan and ledger
//! entries go only to the ship's crew, end to end encrypted to each member, so the server that
//! relays a crew line cannot read it unless it is crew itself.
//!
//! **Keys.** Each member makes an X25519 key for the connection ([`CrewSecret`]), held in memory
//! only, and announces its public half signed with its identity key ([`CrewKey`]); the server
//! puts it in the roster. The identity keys are never used for key agreement.
//!
//! **A message** is sealed once for all its recipients ([`seal`]):
//! - a fresh 32-byte content key `K` and a fresh ephemeral X25519 key `e`;
//! - per recipient with crew key `R`: `wrap = HKDF-SHA256(salt = e.pub || R, ikm = X25519(e, R),
//!   info = WRAP_INFO)`, and `K` sealed with ChaCha20-Poly1305 under `wrap` (nonce zero, once per
//!   key), bound to the message header;
//! - the plaintext cut into parts of at most [`PART_BYTES`], each sealed under `K` with the part
//!   number as nonce and the header as associated data, so every line fits the 64 KiB frame;
//! - each part signed with the sender's identity key, so neither the server nor another member
//!   can forge or alter one.
//!
//! A receiver verifies the signature against the sender's identity key, unwraps `K` with its
//! own crew secret, opens the part, and [`Reassembly`] puts the parts back together. Message ids
//! only rise per sender, so an old message played again is dropped.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce as AeadNonce};
use hkdf::Hkdf;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::identity::{Identity, PublicKey, Signature};
use crate::structure::MemberId;

/// The domain tag of a crew key announcement's signature.
pub const KEY_TAG: &[u8] = b"hardpoint-crew-key-v1";
/// The domain tag of a crew part's signature and associated data.
pub const PART_TAG: &[u8] = b"hardpoint-crew-part-v1";
/// HKDF info for the per-recipient wrapping key.
pub const WRAP_INFO: &[u8] = b"hardpoint-crew-wrap-v1";
/// Recipients of one message: a ship's crew, its owner included.
pub const MAX_CREW: usize = 16;
/// Plaintext bytes per part: with [`MAX_CREW`] recipients a part stays well under the frame cap.
pub const PART_BYTES: usize = 32 * 1024;
/// Parts per message, so at most 1 MiB of plaintext.
pub const MAX_PARTS: u16 = 32;
pub const MAX_PAYLOAD: usize = PART_BYTES * MAX_PARTS as usize;
/// The version of [`CrewPayload`].
pub const PAYLOAD_SCHEMA: u32 = 1;
/// Messages being put back together per sender; an older one is dropped.
const PENDING_PER_SENDER: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CrewError {
    #[error("nothing to share with: no crew member is connected with ship sharing")]
    NoRecipients,
    #[error("a crew has at most {MAX_CREW} members")]
    TooManyRecipients,
    #[error("the ship's plan is too large to share ({0} KiB, at most 1024 KiB)")]
    TooLarge(usize),
    #[error("a crew key is not usable")]
    BadKey,
    #[error("the crew line is not signed by its sender")]
    BadSignature,
    #[error("the crew line is not addressed to this member")]
    NotForMe,
    #[error("the crew line cannot be opened")]
    CannotOpen,
    #[error("the crew line's parts do not add up")]
    BadParts,
    #[error("no randomness available: {0}")]
    Random(String),
}

fn random<const N: usize>() -> Result<[u8; N], CrewError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| CrewError::Random(e.to_string()))?;
    Ok(bytes)
}

/// An X25519 public key, as unpadded base64url.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CrewPublic(pub [u8; 32]);

impl fmt::Debug for CrewPublic {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "CrewPublic({self})")
    }
}

impl fmt::Display for CrewPublic {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&URL_SAFE_NO_PAD.encode(self.0))
    }
}

impl FromStr for CrewPublic {
    type Err = CrewError;

    fn from_str(s: &str) -> Result<Self, CrewError> {
        let bytes = URL_SAFE_NO_PAD.decode(s).map_err(|_| CrewError::BadKey)?;
        Ok(Self(bytes.try_into().map_err(|_| CrewError::BadKey)?))
    }
}

impl Serialize for CrewPublic {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for CrewPublic {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// Sealed bytes, as unpadded base64url.
#[derive(Clone, PartialEq, Eq)]
pub struct Sealed(pub Vec<u8>);

impl fmt::Debug for Sealed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Sealed({} bytes)", self.0.len())
    }
}

impl Serialize for Sealed {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&URL_SAFE_NO_PAD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Sealed {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        URL_SAFE_NO_PAD
            .decode(text)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

/// A member's crew key for this connection, signed with their identity key over
/// [`KEY_TAG`], the event id and the key. Sent as `crewKey`; carried in the roster as `crew`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewKey {
    pub key: CrewPublic,
    pub sig: Signature,
}

fn key_bytes(event: &str, key: &CrewPublic) -> Vec<u8> {
    let mut out = Vec::new();
    field(&mut out, KEY_TAG);
    field(&mut out, event.as_bytes());
    field(&mut out, &key.0);
    out
}

/// Length-prefixed, so no two field lists give the same bytes.
fn field(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(bytes);
}

impl CrewKey {
    /// Whether `identity` signed this key for `event`.
    pub fn verify(&self, identity: &PublicKey, event: &str) -> bool {
        identity
            .verify(&key_bytes(event, &self.key), &self.sig)
            .is_ok()
    }
}

/// This member's crew secret for one connection. Never written anywhere.
pub struct CrewSecret {
    secret: x25519_dalek::StaticSecret,
    public: CrewPublic,
}

impl fmt::Debug for CrewSecret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "CrewSecret({})", self.public)
    }
}

impl CrewSecret {
    pub fn generate() -> Result<Self, CrewError> {
        Ok(Self::from_bytes(*Zeroizing::new(random::<32>()?)))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        let secret = x25519_dalek::StaticSecret::from(bytes);
        let public = CrewPublic(x25519_dalek::PublicKey::from(&secret).to_bytes());
        Self { secret, public }
    }

    pub fn public(&self) -> CrewPublic {
        self.public
    }

    /// The signed announcement for `event`.
    pub fn announce(&self, identity: &Identity, event: &str) -> CrewKey {
        CrewKey {
            key: self.public,
            sig: identity.sign(&key_bytes(event, &self.public)),
        }
    }
}

/// One recipient of a part: their member id and the content key sealed to their crew key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipient {
    pub member: MemberId,
    pub key: Sealed,
}

/// One crew line, as the server sees it: who from, who to, and bytes it cannot read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewPart {
    pub from: MemberId,
    pub to: Vec<Recipient>,
    /// Rises per sender; every part of one message has the same.
    pub msg: u64,
    /// From 0.
    pub part: u16,
    pub parts: u16,
    /// The message's ephemeral X25519 key.
    pub eph: CrewPublic,
    pub data: Sealed,
    pub sig: Signature,
}

impl CrewPart {
    /// The members named, once each, in order.
    pub fn recipients(&self) -> Vec<&str> {
        let mut seen = Vec::new();
        for r in &self.to {
            if !seen.contains(&r.member.as_str()) {
                seen.push(r.member.as_str());
            }
        }
        seen
    }

    /// The bytes the sender signs: everything but the signature.
    fn signed(&self, event: &str) -> Vec<u8> {
        let mut out = header(event, &self.from, self.msg, &self.eph);
        field(&mut out, &self.part.to_be_bytes());
        field(&mut out, &self.parts.to_be_bytes());
        for r in &self.to {
            field(&mut out, r.member.as_bytes());
            field(&mut out, &r.key.0);
        }
        field(&mut out, &self.data.0);
        out
    }
}

/// What binds a wrapped key and a part to one message of one sender in one event.
fn header(event: &str, from: &str, msg: u64, eph: &CrewPublic) -> Vec<u8> {
    let mut out = Vec::new();
    field(&mut out, PART_TAG);
    field(&mut out, event.as_bytes());
    field(&mut out, from.as_bytes());
    field(&mut out, &msg.to_be_bytes());
    field(&mut out, &eph.0);
    out
}

fn part_nonce(part: u16) -> AeadNonce {
    let mut n = [0u8; 12];
    n[10..].copy_from_slice(&part.to_be_bytes());
    AeadNonce::from(n)
}

fn wrap_key(shared: &[u8; 32], eph: &CrewPublic, to: &CrewPublic) -> Zeroizing<[u8; 32]> {
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(&eph.0);
    salt[32..].copy_from_slice(&to.0);
    let mut out = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(&salt), shared)
        .expand(WRAP_INFO, out.as_mut())
        .unwrap_or_default();
    out
}

/// Seals `plaintext` from `from` (this member, signing with `identity`) in `event` to every
/// member in `to` with their crew key, as message `msg`: one line per part.
pub fn seal(
    identity: &Identity,
    from: &str,
    event: &str,
    msg: u64,
    to: &[(MemberId, CrewPublic)],
    plaintext: &[u8],
) -> Result<Vec<CrewPart>, CrewError> {
    if to.is_empty() {
        return Err(CrewError::NoRecipients);
    }
    if to.len() > MAX_CREW {
        return Err(CrewError::TooManyRecipients);
    }
    if plaintext.len() > MAX_PAYLOAD {
        return Err(CrewError::TooLarge(plaintext.len().div_ceil(1024)));
    }
    let content = Zeroizing::new(random::<32>()?);
    let eph_secret = x25519_dalek::StaticSecret::from(*Zeroizing::new(random::<32>()?));
    let eph = CrewPublic(x25519_dalek::PublicKey::from(&eph_secret).to_bytes());
    let head = header(event, from, msg, &eph);
    let mut recipients = Vec::with_capacity(to.len());
    for (member, key) in to {
        let shared = eph_secret.diffie_hellman(&x25519_dalek::PublicKey::from(key.0));
        if !shared.was_contributory() {
            return Err(CrewError::BadKey);
        }
        let wrap = wrap_key(shared.as_bytes(), &eph, key);
        let sealed = ChaCha20Poly1305::new(Key::from_slice(wrap.as_ref()))
            .encrypt(
                &AeadNonce::default(),
                Payload {
                    msg: content.as_ref(),
                    aad: &head,
                },
            )
            .map_err(|_| CrewError::CannotOpen)?;
        recipients.push(Recipient {
            member: member.clone(),
            key: Sealed(sealed),
        });
    }
    let cipher = ChaCha20Poly1305::new(Key::from_slice(content.as_ref()));
    let chunks: Vec<&[u8]> = if plaintext.is_empty() {
        vec![&[]]
    } else {
        plaintext.chunks(PART_BYTES).collect()
    };
    let parts = u16::try_from(chunks.len()).map_err(|_| CrewError::TooLarge(0))?;
    let mut out = Vec::with_capacity(chunks.len());
    for (i, chunk) in chunks.into_iter().enumerate() {
        let part = u16::try_from(i).map_err(|_| CrewError::BadParts)?;
        let aad = part_aad(&head, part, parts);
        let data = cipher
            .encrypt(
                &part_nonce(part),
                Payload {
                    msg: chunk,
                    aad: &aad,
                },
            )
            .map_err(|_| CrewError::CannotOpen)?;
        let mut line = CrewPart {
            from: from.to_owned(),
            to: recipients.clone(),
            msg,
            part,
            parts,
            eph,
            data: Sealed(data),
            sig: identity.sign(&[]),
        };
        line.sig = identity.sign(&line.signed(event));
        out.push(line);
    }
    Ok(out)
}

fn part_aad(head: &[u8], part: u16, parts: u16) -> Vec<u8> {
    let mut aad = head.to_vec();
    field(&mut aad, &part.to_be_bytes());
    field(&mut aad, &parts.to_be_bytes());
    aad
}

/// Opens one part addressed to `me`, sent by the holder of `sender` (the identity key the
/// roster gives for `part.from`), in `event`.
pub fn open(
    secret: &CrewSecret,
    me: &str,
    event: &str,
    sender: &PublicKey,
    part: &CrewPart,
) -> Result<Vec<u8>, CrewError> {
    if part.parts == 0 || part.parts > MAX_PARTS || part.part >= part.parts {
        return Err(CrewError::BadParts);
    }
    sender
        .verify(&part.signed(event), &part.sig)
        .map_err(|_| CrewError::BadSignature)?;
    let mine = part
        .to
        .iter()
        .find(|r| r.member == me)
        .ok_or(CrewError::NotForMe)?;
    let shared = secret
        .secret
        .diffie_hellman(&x25519_dalek::PublicKey::from(part.eph.0));
    if !shared.was_contributory() {
        return Err(CrewError::BadKey);
    }
    let head = header(event, &part.from, part.msg, &part.eph);
    let wrap = wrap_key(shared.as_bytes(), &part.eph, &secret.public);
    let content = Zeroizing::new(
        ChaCha20Poly1305::new(Key::from_slice(wrap.as_ref()))
            .decrypt(
                &AeadNonce::default(),
                Payload {
                    msg: &mine.key.0,
                    aad: &head,
                },
            )
            .map_err(|_| CrewError::CannotOpen)?,
    );
    if content.len() != 32 {
        return Err(CrewError::CannotOpen);
    }
    ChaCha20Poly1305::new(Key::from_slice(&content))
        .decrypt(
            &part_nonce(part.part),
            Payload {
                msg: &part.data.0,
                aad: &part_aad(&head, part.part, part.parts),
            },
        )
        .map_err(|_| CrewError::CannotOpen)
}

struct Pending {
    msg: u64,
    parts: Vec<Option<Vec<u8>>>,
}

/// Puts opened parts back together, per sender. A message at or below the last one completed
/// from that sender is dropped, so a line played again changes nothing.
#[derive(Default)]
pub struct Reassembly {
    pending: HashMap<MemberId, Vec<Pending>>,
    done: HashMap<MemberId, u64>,
}

impl Reassembly {
    /// The whole plaintext once its last part is in.
    pub fn push(
        &mut self,
        from: &str,
        msg: u64,
        part: u16,
        parts: u16,
        bytes: Vec<u8>,
    ) -> Option<Vec<u8>> {
        if self.done.get(from).is_some_and(|d| msg <= *d) || part >= parts {
            return None;
        }
        let list = self.pending.entry(from.to_owned()).or_default();
        let i = match list.iter().position(|p| p.msg == msg) {
            Some(i) => i,
            None => {
                if list.len() >= PENDING_PER_SENDER {
                    list.sort_by_key(|p| p.msg);
                    list.remove(0);
                }
                list.push(Pending {
                    msg,
                    parts: vec![None; usize::from(parts)],
                });
                list.len() - 1
            }
        };
        let pending = &mut list[i];
        if pending.parts.len() != usize::from(parts) {
            return None;
        }
        pending.parts[usize::from(part)] = Some(bytes);
        if pending.parts.iter().any(Option::is_none) {
            return None;
        }
        let whole: Vec<u8> = list
            .remove(i)
            .parts
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        list.retain(|p| p.msg > msg);
        self.done.insert(from.to_owned(), msg);
        Some(whole)
    }

    /// Forgets everything, as at the end of a session.
    pub fn clear(&mut self) {
        self.pending.clear();
        self.done.clear();
    }
}

/// Why a member is off a ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OffReason {
    /// The ship's owner took this member off the crew.
    Removed,
    /// The ship's owner closed the shared ship.
    Closed,
}

/// One owner's ledger entries for a ship, opaque here (the cargo data model's own versioned
/// JSON).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnedEntries {
    pub owner: MemberId,
    pub entries: Value,
}

/// What a crew message says, once opened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CrewBody {
    /// The ship's owner to its crew: the whole current state, for a member just added, a crew
    /// change or a member's new key.
    Ship {
        ship: String,
        name: String,
        owner: MemberId,
        /// The crew, the owner not included.
        crew: Vec<MemberId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plan: Option<Value>,
        #[serde(default)]
        entries: Vec<OwnedEntries>,
    },
    /// Any crew member: the ship's plan (grid, placements, route) as it is now.
    Plan { ship: String, plan: Value },
    /// A crew member's own entries for the ship, all of them; `None` takes them off. The ship's
    /// owner may take off anyone's.
    Entries {
        ship: String,
        owner: MemberId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entries: Option<Value>,
    },
    /// The ship's owner: this member is off the ship.
    Off { ship: String, reason: OffReason },
    /// A member leaving the crew; with `take`, their entries go with them.
    Leave {
        ship: String,
        #[serde(default)]
        take: bool,
    },
}

impl CrewBody {
    pub fn ship(&self) -> &str {
        match self {
            Self::Ship { ship, .. }
            | Self::Plan { ship, .. }
            | Self::Entries { ship, .. }
            | Self::Off { ship, .. }
            | Self::Leave { ship, .. } => ship,
        }
    }
}

/// The plaintext of a crew message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrewPayload {
    pub schema: u32,
    pub body: CrewBody,
}

impl CrewPayload {
    pub fn new(body: CrewBody) -> Self {
        Self {
            schema: PAYLOAD_SCHEMA,
            body,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// `None` for a newer schema or bytes that do not read.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice::<Self>(bytes)
            .ok()
            .filter(|p| p.schema == PAYLOAD_SCHEMA)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{MAX_FRAME_BYTES, Message};

    struct Member {
        identity: Identity,
        secret: CrewSecret,
    }

    impl Member {
        fn new(n: u8) -> Self {
            Self {
                identity: Identity::from_seed([n; 32]),
                secret: CrewSecret::from_bytes([n.wrapping_add(100); 32]),
            }
        }

        fn id(&self) -> String {
            self.identity.public().to_string()
        }

        fn to(&self) -> (MemberId, CrewPublic) {
            (self.id(), self.secret.public())
        }
    }

    fn whole(parts: &[CrewPart], m: &Member, sender: &Member) -> Option<Vec<u8>> {
        let mut r = Reassembly::default();
        let mut out = None;
        for p in parts {
            let bytes = open(&m.secret, &m.id(), "p2p-1", &sender.identity.public(), p).ok()?;
            out = r.push(&p.from, p.msg, p.part, p.parts, bytes);
        }
        out
    }

    #[test]
    fn a_key_announcement_verifies_for_its_event_and_signer_only() {
        let a = Member::new(1);
        let k = a.secret.announce(&a.identity, "p2p-1");
        assert!(k.verify(&a.identity.public(), "p2p-1"));
        assert!(!k.verify(&a.identity.public(), "p2p-2"));
        assert!(!k.verify(&Member::new(2).identity.public(), "p2p-1"));
        let mut swapped = k;
        swapped.key = Member::new(3).secret.public();
        assert!(!swapped.verify(&a.identity.public(), "p2p-1"));
    }

    #[test]
    fn only_the_crew_named_can_open_a_message() {
        let (owner, crew, host) = (Member::new(1), Member::new(2), Member::new(3));
        let text = b"{\"plan\":1}".to_vec();
        let parts = seal(
            &owner.identity,
            &owner.id(),
            "p2p-1",
            7,
            &[crew.to()],
            &text,
        )
        .unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(whole(&parts, &crew, &owner), Some(text.clone()));
        // The relaying host is not named and holds no key that opens it.
        assert_eq!(
            open(
                &host.secret,
                &host.id(),
                "p2p-1",
                &owner.identity.public(),
                &parts[0]
            ),
            Err(CrewError::NotForMe)
        );
        let mut renamed = parts[0].clone();
        renamed.to[0].member = host.id();
        assert_eq!(
            open(
                &host.secret,
                &host.id(),
                "p2p-1",
                &owner.identity.public(),
                &renamed
            ),
            Err(CrewError::BadSignature)
        );
        // The wire text never carries the plaintext.
        let line = String::from_utf8(Message::Crew(parts[0].clone()).encode()).unwrap();
        assert!(!line.contains("plan"), "{line}");
    }

    #[test]
    fn a_forged_or_altered_part_is_refused() {
        let (owner, crew, host) = (Member::new(1), Member::new(2), Member::new(3));
        let parts = seal(&owner.identity, &owner.id(), "p2p-1", 1, &[crew.to()], b"x").unwrap();
        // The host seals its own message to the crew and claims it is the owner's.
        let mut forged = seal(
            &host.identity,
            &owner.id(),
            "p2p-1",
            2,
            &[crew.to()],
            b"evil",
        )
        .unwrap();
        assert_eq!(
            open(
                &crew.secret,
                &crew.id(),
                "p2p-1",
                &owner.identity.public(),
                &forged[0]
            ),
            Err(CrewError::BadSignature)
        );
        forged[0].sig = parts[0].sig;
        assert!(
            open(
                &crew.secret,
                &crew.id(),
                "p2p-1",
                &owner.identity.public(),
                &forged[0]
            )
            .is_err()
        );
        let mut flipped = parts[0].clone();
        flipped.data.0[0] ^= 1;
        assert!(
            open(
                &crew.secret,
                &crew.id(),
                "p2p-1",
                &owner.identity.public(),
                &flipped
            )
            .is_err()
        );
        // Another event's session.
        assert!(
            open(
                &crew.secret,
                &crew.id(),
                "p2p-2",
                &owner.identity.public(),
                &parts[0]
            )
            .is_err()
        );
        // A member's old key (a reconnect) cannot open it.
        let old = CrewSecret::from_bytes([9; 32]);
        assert_eq!(
            open(
                &old,
                &crew.id(),
                "p2p-1",
                &owner.identity.public(),
                &parts[0]
            ),
            Err(CrewError::CannotOpen)
        );
    }

    #[test]
    fn a_large_plan_is_cut_into_parts_that_each_fit_a_frame() {
        let owner = Member::new(1);
        let crew: Vec<Member> = (2..2 + MAX_CREW as u8).map(Member::new).collect();
        let to: Vec<_> = crew.iter().map(Member::to).collect();
        let text: Vec<u8> = (0..MAX_PAYLOAD).map(|i| (i % 251) as u8).collect();
        let parts = seal(&owner.identity, &owner.id(), "p2p-1", 3, &to, &text).unwrap();
        assert_eq!(parts.len(), usize::from(MAX_PARTS));
        for p in &parts {
            let line = Message::Crew(p.clone()).encode();
            assert!(line.len() <= MAX_FRAME_BYTES, "{} bytes", line.len());
            assert_eq!(Message::decode(&line).unwrap(), Message::Crew(p.clone()));
        }
        // Out of order, and each crew member gets the same plaintext.
        let mut shuffled = parts.clone();
        shuffled.reverse();
        assert_eq!(
            whole(&shuffled, &crew[0], &owner).as_deref(),
            Some(&text[..])
        );
        assert_eq!(
            whole(&parts, &crew[MAX_CREW - 1], &owner).as_deref(),
            Some(&text[..])
        );
        assert_eq!(
            seal(
                &owner.identity,
                &owner.id(),
                "p2p-1",
                4,
                &to,
                &vec![0; MAX_PAYLOAD + 1]
            ),
            Err(CrewError::TooLarge(1025))
        );
        let mut too_many = to.clone();
        too_many.push(owner.to());
        assert_eq!(
            seal(&owner.identity, &owner.id(), "p2p-1", 4, &too_many, b"x"),
            Err(CrewError::TooManyRecipients)
        );
        assert_eq!(
            seal(&owner.identity, &owner.id(), "p2p-1", 4, &[], b"x"),
            Err(CrewError::NoRecipients)
        );
    }

    #[test]
    fn a_message_played_again_is_dropped() {
        let mut r = Reassembly::default();
        assert_eq!(r.push("a", 5, 0, 1, b"x".to_vec()), Some(b"x".to_vec()));
        assert_eq!(r.push("a", 5, 0, 1, b"x".to_vec()), None);
        assert_eq!(r.push("a", 4, 0, 1, b"y".to_vec()), None);
        assert_eq!(r.push("b", 4, 0, 1, b"y".to_vec()), Some(b"y".to_vec()));
        // Two parts, the second first.
        assert_eq!(r.push("a", 6, 1, 2, b"2".to_vec()), None);
        assert_eq!(r.push("a", 6, 0, 2, b"1".to_vec()), Some(b"12".to_vec()));
        // A part count that changes mid-message is ignored.
        assert_eq!(r.push("a", 7, 0, 2, b"1".to_vec()), None);
        assert_eq!(r.push("a", 7, 1, 3, b"2".to_vec()), None);
    }

    #[test]
    fn a_low_order_crew_key_is_refused() {
        let owner = Member::new(1);
        let zero = CrewPublic([0; 32]);
        assert_eq!(
            seal(
                &owner.identity,
                &owner.id(),
                "e",
                1,
                &[("x".to_owned(), zero)],
                b"x"
            ),
            Err(CrewError::BadKey)
        );
    }

    #[test]
    fn payloads_are_versioned_and_shapes_are_exact() {
        let p = CrewPayload::new(CrewBody::Entries {
            ship: "s1".to_owned(),
            owner: "m".to_owned(),
            entries: None,
        });
        assert_eq!(
            String::from_utf8(p.to_bytes()).unwrap(),
            r#"{"schema":1,"body":{"kind":"entries","ship":"s1","owner":"m"}}"#
        );
        assert_eq!(CrewPayload::from_bytes(&p.to_bytes()), Some(p));
        assert_eq!(
            CrewPayload::from_bytes(br#"{"schema":2,"body":{"kind":"leave","ship":"s"}}"#),
            None
        );
        let Some(CrewPayload {
            body: CrewBody::Leave { take, .. },
            ..
        }) = CrewPayload::from_bytes(br#"{"schema":1,"body":{"kind":"leave","ship":"s"}}"#)
        else {
            panic!("not leave");
        };
        assert!(!take);
    }
}
