# Ship crew: share your ship with its crew

New in 0.4.2. The owner of a cargo ship can pick a crew, and share the ship's cargo grid,
contracts and route with them.

Crew sharing works in a [peer-to-peer session](Fleet-P2P.md), and in a [CIC event](Fleet-CIC.md)
when the CIC relay offers crew sharing. Outside a session the crew picker says "Join or host a
fleet session to share a ship."

## Pick your crew

1. Host or join a [peer-to-peer fleet](Fleet-P2P.md), or join a [CIC event](Fleet-CIC.md).
2. Open the [Cargo](Cargo.md) tab and press the **Crew** button above the grid. It reads
   **Crew: you + 0** until you add someone.
3. Press **Share this ship with a crew**.
4. Press **Add** beside each player you want on the crew. A crew has at most 16 people. In a
   CIC event the list shows the members your place in the event lets you see.

To end it, press **Stop sharing this ship**. The owner can **Remove** a member; a member can
**Leave**.

![The Crew button open outside a fleet session: Join or host a fleet session to share a ship](../screenshots/crew-picker.png)

![The crew list in a peer-to-peer session: you as ship owner, two wingmates on the crew and one more you can add](../screenshots/crew-members.png)

## Who sees what

| Who | What they get from your ship |
|---|---|
| Your crew | The ship's cargo grid, contracts and route |
| Others in the session | Nothing from the ship. They still see your card, with only the fields you send |
| The peer-to-peer host, when not on the crew | Nothing it can read: ship data is end to end encrypted to the crew |
| The CIC relay | Nothing it can read: it passes the encrypted lines and counts them |
| Others in the CIC event | Nothing from the ship |

A crew member can add their own contracts. They show on the ship as theirs, with their own
letter. When a member leaves or is removed, their contracts and boxes stay aboard, marked as
theirs, until they or the ship's owner take them off. Their own ledger stays theirs.

What crew sharing passes between you is held in memory for the session only, with no history.

## Through CIC

Crew sharing through CIC needs a CIC relay that offers it: CIC 0.3.1 or later. In a CIC event,
the relay passes crew lines only between members of the same open event. They
are end to end encrypted to the crew. The encryption holds against a relay that follows the
protocol, against its logs and against its disk. The relay never reads, stores or logs them; it
counts them only.

- Any two members of the same event can share a ship. Your seat and units in the event do not
  limit who may be on your crew.
- The encryption does not hold against a relay that lies about who a member is: the members'
  keys come from the relay. Share a ship through a CIC relay only when you trust the people who run it.

Source: `PROTOCOL.md`, section 4.12.

Crew sharing is not the CIC contract board. **Share to CIC** on the Cargo tab puts one contract
on the event's board, where everyone in the event sees it and the relay can read it; your grid,
box layout and route still go to your crew only. See [Cargo](Cargo.md#share-to-cic).

## Your card

Your card is separate: what it carries is still set under **What I send** (see [What you
share](Fleet-CIC.md#what-you-share)). 0.4.2 adds a group there, **Location (place names, no
coordinates)**, off until you turn it on, and **Other values**, for any value its entry in `actions.json` marks
shareable ([Share any value](Fleet-P2P.md#share-any-value)). Cargo and contracts are not card
fields.

## Mixed versions

The crew feature is agreed when Hardpoint connects, to a host or to a CIC relay, so older
Hardpoints and older relays keep working with you. There is no change to the fleet protocol's
major version. Ship data is sent only to Hardpoints and relays that support crew sharing.

- A player on v0.1.1 in your session stays connected and sees cards as before. In your crew
  picker they show "Their Hardpoint needs an update for ship sharing", and you cannot add them.
- If the host runs v0.1.1, the picker says "The host's Hardpoint needs an update for ship
  sharing".
- If the CIC relay does not offer crew sharing (CIC 0.1.0 does not), Hardpoint sends it nothing for crew, and the
  picker says "This CIC relay needs an update for ship sharing; a peer-to-peer session works now". Your fleet card works as
  before.
- A player on v0.1.1 in a CIC event shows "Their Hardpoint needs an update for ship sharing",
  as in a peer-to-peer session.

## See also

- [Cargo](Cargo.md) and [Map](Map.md): what the crew get.
- [Peer to peer](Fleet-P2P.md): host or join a session.
- [Fleet with CIC](Fleet-CIC.md): join an event.
