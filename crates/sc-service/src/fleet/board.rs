//! The contract board's link to a CIC relay (fleet-proto 0.6.0, `contracts` and `ask`): the rows
//! the relay sends, the asks this player gets as an owner, and the answers to this player's own
//! asks. Memory only: nothing here is written to disk, and all of it goes with the connection.
//!
//! Nothing is sent over a connection whose welcome does not list the capability: an older relay
//! closes on a line type it does not know. A peer-to-peer host never offers it, so the board is
//! CIC only.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use fleet_proto::Message;
use fleet_proto::contracts::{AskerAnswer, ContractShare, OwnerAnswer, ShareRefusal, is_share_id};
use serde::Serialize;
use tokio::sync::{mpsc, watch};

/// Why Share to CIC cannot be pressed, as the button says.
pub const OLD_CIC: &str = "This CIC can't show contracts yet";
pub const NEEDS_CIC: &str = "Needs a CIC server";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    /// Online to a relay whose welcome lists `contracts`.
    Ready,
    /// Online to a CIC relay without it.
    OldCic,
    /// Peer to peer, offline or no fleet.
    NeedsCic,
}

impl Availability {
    pub fn reason(self) -> Option<&'static str> {
        match self {
            Self::Ready => None,
            Self::OldCic => Some(OLD_CIC),
            Self::NeedsCic => Some(NEEDS_CIC),
        }
    }
}

struct IncomingAsk {
    id: String,
    share: String,
    from: String,
    until: Instant,
}

/// This player's own ask for a row: open until the relay answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Open,
    Answered(AskerAnswer, Instant),
}

#[derive(Default)]
struct Inner {
    availability: Option<Availability>,
    out: Option<mpsc::UnboundedSender<Message>>,
    ask: bool,
    /// Rises on every connection that takes board messages, so the owner's shares are sent again.
    epoch: u64,
    rows: BTreeMap<String, ContractShare>,
    asks: Vec<IncomingAsk>,
    mine: BTreeMap<String, Asked>,
    removed: Vec<String>,
    /// New shares the relay did not put on the board, and why (`share-refused`).
    refused: Vec<(String, ShareRefusal)>,
}

impl Inner {
    fn availability(&self) -> Availability {
        self.availability.unwrap_or(Availability::NeedsCic)
    }

    fn forget(&mut self, share: &str) {
        self.rows.remove(share);
        self.asks.retain(|a| a.share != share);
        self.mine.remove(share);
    }

    fn prune(&mut self, now: Instant) {
        self.asks.retain(|a| a.until > now);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskView {
    pub id: String,
    pub share: String,
    pub from: String,
    pub expires_in_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardView {
    pub availability: Availability,
    pub reason: Option<&'static str>,
    /// Asks may be sent and answered.
    pub ask: bool,
    pub rows: Vec<ContractShare>,
    /// Asks for this player's own shares.
    pub asks: Vec<AskView>,
    /// This player's own asks: `asked`, or the relay's answer word.
    pub mine: BTreeMap<String, String>,
}

#[derive(Default)]
pub struct FleetBoard {
    inner: Mutex<Inner>,
    changes: watch::Sender<u64>,
}

impl FleetBoard {
    fn changed(&self) {
        self.changes.send_modify(|n| *n += 1);
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    /// Attached to an event: `out` only when the welcome lists `contracts`.
    pub(crate) fn joined(
        &self,
        hosted: bool,
        out: Option<mpsc::UnboundedSender<Message>>,
        ask: bool,
    ) {
        let mut inner = lock(&self.inner);
        inner.rows.clear();
        inner.asks.clear();
        inner.mine.clear();
        inner.availability = Some(match (&out, hosted) {
            (Some(_), _) => Availability::Ready,
            (None, true) => Availability::OldCic,
            (None, false) => Availability::NeedsCic,
        });
        inner.ask = ask && out.is_some();
        if out.is_some() {
            inner.epoch += 1;
        }
        inner.out = out;
        drop(inner);
        self.changed();
    }

    /// The connection ended: the relay drops this player's rows, so everything here goes too.
    pub(crate) fn ended(&self) {
        let mut inner = lock(&self.inner);
        let removed = std::mem::take(&mut inner.removed);
        let refused = std::mem::take(&mut inner.refused);
        *inner = Inner {
            epoch: inner.epoch,
            removed,
            refused,
            ..Inner::default()
        };
        drop(inner);
        self.changed();
    }

    /// A board or ask message from the relay; false for one this does not take.
    pub(crate) fn receive(&self, message: Message) -> bool {
        let mut inner = lock(&self.inner);
        if inner.out.is_none() {
            return false;
        }
        let now = Instant::now();
        match message {
            Message::ContractShare(share) => {
                if share.check().is_err() || share.owner.is_none() {
                    return true;
                }
                let gone = share.done;
                if gone {
                    inner.mine.remove(&share.share);
                }
                inner.rows.insert(share.share.clone(), share);
            }
            Message::ContractUnshare { share } => inner.forget(&share),
            Message::ContractRemoved { share } => {
                inner.forget(&share);
                if is_share_id(&share) && !inner.removed.contains(&share) {
                    inner.removed.push(share);
                }
            }
            Message::ContractRefused { share, reason } => {
                inner.forget(&share);
                if is_share_id(&share) {
                    inner.refused.retain(|(s, _)| *s != share);
                    inner.refused.push((share, reason));
                }
            }
            Message::Ask {
                share,
                id: Some(id),
                from,
                for_ms,
            } if inner.ask => {
                inner.prune(now);
                if !inner.asks.iter().any(|a| a.id == id) {
                    let ms = for_ms.unwrap_or(fleet_proto::contracts::ASK_MS as u64);
                    inner.asks.push(IncomingAsk {
                        id,
                        share,
                        from: fleet_proto::contracts::clean(
                            from.as_deref().unwrap_or("A member"),
                            fleet_proto::card::MAX_HANDLE,
                        ),
                        until: now + Duration::from_millis(ms.min(ASK_CAP_MS)),
                    });
                }
            }
            Message::AskAnswer { share, answer } if inner.ask => {
                inner.mine.insert(share, Asked::Answered(answer, now));
            }
            _ => return false,
        }
        drop(inner);
        self.changed();
        true
    }

    /// Sends `message` when the connection takes it; false when it does not, so nothing is sent.
    pub(crate) fn send(&self, message: Message) -> bool {
        let inner = lock(&self.inner);
        let ask = matches!(
            message,
            Message::Ask { .. } | Message::AskReply { .. } | Message::AskAnswer { .. }
        );
        if ask && !inner.ask {
            return false;
        }
        inner.out.as_ref().is_some_and(|o| o.send(message).is_ok())
    }

    /// The connection's epoch while it takes board messages.
    pub fn ready(&self) -> Option<u64> {
        let inner = lock(&self.inner);
        inner.out.is_some().then_some(inner.epoch)
    }

    pub fn availability(&self) -> Availability {
        lock(&self.inner).availability()
    }

    /// Shares an admin removed, not yet taken by the Cargo tab.
    pub fn take_removed(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.inner).removed)
    }

    /// New shares the relay refused, not yet taken by the Cargo tab.
    pub fn take_refused(&self) -> Vec<(String, ShareRefusal)> {
        std::mem::take(&mut lock(&self.inner).refused)
    }

    /// This player asks the owner of `share` to share it in game.
    pub fn ask(&self, share: &str) -> Result<(), String> {
        let mut inner = lock(&self.inner);
        if !inner.ask {
            return Err(inner.availability().reason().unwrap_or(OLD_CIC).to_owned());
        }
        let Some(row) = inner.rows.get(share) else {
            return Err("That contract is no longer on the board".to_owned());
        };
        if row.done {
            return Err("That contract is done".to_owned());
        }
        let now = Instant::now();
        match inner.mine.get(share) {
            Some(Asked::Open) => return Ok(()),
            Some(Asked::Answered(AskerAnswer::NotNow, at)) if now.duration_since(*at) < NOT_NOW => {
                return Err("Not now: ask again in 10 minutes".to_owned());
            }
            _ => {}
        }
        let sent = inner.out.as_ref().is_some_and(|o| {
            o.send(Message::Ask {
                share: share.to_owned(),
                id: None,
                from: None,
                for_ms: None,
            })
            .is_ok()
        });
        if !sent {
            return Err("Not connected to the fleet".to_owned());
        }
        inner.mine.insert(share.to_owned(), Asked::Open);
        drop(inner);
        self.changed();
        Ok(())
    }

    /// The owner's answer to ask `id`; the line goes.
    pub fn reply(&self, id: &str, answer: OwnerAnswer) -> Result<(), String> {
        let mut inner = lock(&self.inner);
        if answer == OwnerAnswer::Other {
            return Err("answer must be share, notNow or mute".to_owned());
        }
        let Some(i) = inner.asks.iter().position(|a| a.id == id) else {
            return Err("That ask is no longer open".to_owned());
        };
        let sent = inner.ask
            && inner.out.as_ref().is_some_and(|o| {
                o.send(Message::AskReply {
                    id: id.to_owned(),
                    answer,
                })
                .is_ok()
            });
        if !sent {
            return Err("Not connected to the fleet".to_owned());
        }
        inner.asks.remove(i);
        if answer == OwnerAnswer::Mute {
            inner.asks.clear();
        }
        drop(inner);
        self.changed();
        Ok(())
    }

    /// The asks for a share this player stopped sharing go with it.
    pub(crate) fn share_gone(&self, share: &str) {
        let mut inner = lock(&self.inner);
        inner.asks.retain(|a| a.share != share);
        drop(inner);
        self.changed();
    }

    pub fn view(&self) -> BoardView {
        let mut inner = lock(&self.inner);
        let now = Instant::now();
        inner.prune(now);
        let availability = inner.availability();
        BoardView {
            availability,
            reason: availability.reason(),
            ask: inner.ask,
            rows: inner.rows.values().cloned().collect(),
            asks: inner
                .asks
                .iter()
                .map(|a| AskView {
                    id: a.id.clone(),
                    share: a.share.clone(),
                    from: a.from.clone(),
                    expires_in_ms: u64::try_from(a.until.duration_since(now).as_millis())
                        .unwrap_or(u64::MAX),
                })
                .collect(),
            mine: inner
                .mine
                .iter()
                .map(|(s, a)| {
                    let word = match a {
                        Asked::Open => "asked",
                        Asked::Answered(w, _) => match w {
                            AskerAnswer::Share => "share",
                            AskerAnswer::NotNow => "notNow",
                            AskerAnswer::NoAnswer => "noAnswer",
                            AskerAnswer::NotTaking => "notTaking",
                            AskerAnswer::Busy => "busy",
                            AskerAnswer::Other => "noAnswer",
                        },
                    };
                    (s.clone(), word.to_owned())
                })
                .collect(),
        }
    }
}

/// The longest an ask line stays up whatever the relay says.
const ASK_CAP_MS: u64 = fleet_proto::contracts::ASK_MS as u64;
const NOT_NOW: Duration = Duration::from_millis(fleet_proto::contracts::NOT_NOW_MS as u64);

#[cfg(test)]
mod tests {
    use super::*;
    use fleet_proto::contracts::{ContractKind, ContractStatus};

    fn row(share: &str, done: bool) -> ContractShare {
        ContractShare {
            share: share.to_owned(),
            owner: Some("u-2".to_owned()),
            handle: Some("Harrow".to_owned()),
            unit: None,
            letter: "A".to_owned(),
            title: "Waste removal".to_owned(),
            kind: ContractKind::Direct,
            giver: None,
            ship: None,
            status: ContractStatus::Todo,
            steps: vec![],
            done,
            location: None,
            away_since_ms: None,
        }
    }

    #[test]
    fn nothing_goes_out_without_the_capability() {
        let b = FleetBoard::default();
        b.joined(true, None, false);
        assert_eq!(b.availability(), Availability::OldCic);
        assert!(!b.send(Message::ContractUnshare {
            share: "AAAAAAAAAA".into()
        }));
        assert!(b.ask("AAAAAAAAAA").is_err());
        b.joined(false, None, false);
        assert_eq!(b.view().reason, Some(NEEDS_CIC));
        // Without `ask`, board messages go but asks do not.
        let (tx, mut rx) = mpsc::unbounded_channel();
        b.joined(true, Some(tx), false);
        assert!(b.send(Message::ContractUnshare {
            share: "AAAAAAAAAA".into()
        }));
        assert!(!b.send(Message::AskReply {
            id: "a".into(),
            answer: OwnerAnswer::Share
        }));
        assert!(rx.try_recv().is_ok() && rx.try_recv().is_err());
    }

    #[test]
    fn an_away_row_carries_its_time_to_the_page_until_the_owner_is_back() {
        let b = FleetBoard::default();
        let (tx, _rx) = mpsc::unbounded_channel();
        b.joined(true, Some(tx), true);
        let away = ContractShare {
            away_since_ms: Some(1_766_412_125_000),
            ..row("AAAAAAAAAA", false)
        };
        assert!(b.receive(Message::ContractShare(away)));
        let page = serde_json::to_value(b.view()).unwrap();
        assert_eq!(page["rows"][0]["awaySinceMs"], 1_766_412_125_000_u64);
        // Back in time: the relay sends the row again without the field.
        assert!(b.receive(Message::ContractShare(row("AAAAAAAAAA", false))));
        let page = serde_json::to_value(b.view()).unwrap();
        assert_eq!(page["rows"].as_array().map(Vec::len), Some(1));
        assert!(page["rows"][0].get("awaySinceMs").is_none(), "{page}");
    }

    #[test]
    fn a_refused_share_goes_to_the_cargo_tab_once_with_its_reason() {
        let b = FleetBoard::default();
        let (tx, _rx) = mpsc::unbounded_channel();
        b.joined(true, Some(tx), true);
        assert!(b.receive(Message::ContractRefused {
            share: "AAAAAAAAAA".into(),
            reason: ShareRefusal::BoardFull,
        }));
        assert!(b.receive(Message::ContractRefused {
            share: "BBBBBBBBBB".into(),
            reason: ShareRefusal::ShareLimit,
        }));
        assert!(b.receive(Message::ContractRefused {
            share: "not an id".into(),
            reason: ShareRefusal::Other,
        }));
        assert_eq!(
            b.take_refused(),
            [
                ("AAAAAAAAAA".to_owned(), ShareRefusal::BoardFull),
                ("BBBBBBBBBB".to_owned(), ShareRefusal::ShareLimit)
            ]
        );
        assert!(b.take_refused().is_empty());
    }

    #[test]
    fn rows_asks_and_answers() {
        let b = FleetBoard::default();
        let (tx, mut rx) = mpsc::unbounded_channel();
        b.joined(true, Some(tx), true);
        let epoch = b.ready().unwrap();
        assert!(b.receive(Message::ContractShare(row("AAAAAAAAAA", false))));
        assert!(b.receive(Message::ContractShare(row("BBBBBBBBBB", true))));
        assert_eq!(b.view().rows.len(), 2);
        assert!(b.ask("BBBBBBBBBB").is_err(), "a done row takes no ask");
        b.ask("AAAAAAAAAA").unwrap();
        assert!(matches!(rx.try_recv(), Ok(Message::Ask { id: None, .. })));
        assert_eq!(b.view().mine["AAAAAAAAAA"], "asked");
        b.receive(Message::AskAnswer {
            share: "AAAAAAAAAA".into(),
            answer: AskerAnswer::NotNow,
        });
        assert_eq!(b.view().mine["AAAAAAAAAA"], "notNow");
        assert!(b.ask("AAAAAAAAAA").is_err(), "not now holds 10 minutes");

        // As an owner: an ask, answered.
        b.receive(Message::Ask {
            share: "CCCCCCCCCC".into(),
            id: Some("k1".into()),
            from: Some("Kestrel".into()),
            for_ms: Some(600_000),
        });
        assert_eq!(b.view().asks[0].from, "Kestrel");
        b.reply("k1", OwnerAnswer::NotNow).unwrap();
        assert!(matches!(
            rx.try_recv(),
            Ok(Message::AskReply {
                answer: OwnerAnswer::NotNow,
                ..
            })
        ));
        assert!(b.view().asks.is_empty());
        // An ask that ran out is gone from the view.
        b.receive(Message::Ask {
            share: "CCCCCCCCCC".into(),
            id: Some("k2".into()),
            from: None,
            for_ms: Some(0),
        });
        assert!(b.view().asks.is_empty());
        // A removal goes to the Cargo tab once; the row goes.
        b.receive(Message::ContractUnshare {
            share: "AAAAAAAAAA".into(),
        });
        b.receive(Message::ContractRemoved {
            share: "CCCCCCCCCC".into(),
        });
        assert_eq!(b.take_removed(), ["CCCCCCCCCC"]);
        assert!(b.take_removed().is_empty());
        b.ended();
        assert!(b.ready().is_none() && b.view().rows.is_empty());
        let (tx, _rx) = mpsc::unbounded_channel();
        b.joined(true, Some(tx), true);
        assert_eq!(b.ready(), Some(epoch + 1), "a new connection resends");
    }
}
