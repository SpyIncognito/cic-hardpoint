# fleet-proto changes

## 0.6.1

- `ContractShare` gains `awaySinceMs` (`away_since_ms`), stamped by the relay while the owner's
  link is down, and `AWAY_MS` (2 minutes), how long such rows stay. `unstamped` drops it. Left
  out of the JSON when absent, so a share reads and writes exactly as in 0.6.0, and a 0.6.0 side
  ignores the field. Protocol 2.2 unchanged (PROTOCOL.md section 4.13).
- `contractRefused { share, reason }` (`ShareRefusal`: `boardFull`, `shareLimit`), relay to the
  owner, when a new share is not put on the board. Sent only where the hello lists the new
  `share-refused` capability, so a side that does not offer it (every 0.6.0 and older side) is
  never sent the line and still sees the drop without a word. A newer reason reads as `other`.

## 0.6.0

- Protocol 2.2: the `contracts` and `ask` capabilities and the contract board's messages (the
  `contracts` module, PROTOCOL.md section 4.13), sent only where the welcome lists them.

## 0.5.0

- New card field `location.place` (Location) in its own consent group, `location`, off unless the
  sender turns it on. Its text is the deepest place the game names; its items are the game's place
  path, system first, with the place id as the label and the shown name as the text. No
  coordinates: the game sends none.
- `Sharing` gains `location`. It is left out of the JSON when off, so a card without location
  reads and writes exactly as in 0.4. A 0.4 viewer ignores the flag and drops the unknown field
  id.
- Protocol 2.1: the `crew` capability, the `crewKey` and `crew` messages, the roster's `crew` key,
  and the `crew` module: crew sharing, end to end encrypted to a shared ship's crew (PROTOCOL.md
  section 4.12). Crew lines go only over a connection where both hellos list `crew`, so a 2.0 side
  never receives one.
- A relay must move to this tag to pass the location field on. Crew routing through a relay is not
  in this version: crew sharing works peer to peer.
## 0.4.2 and earlier

- 0.4.2: peer-to-peer refusal codes, the join code format and the host's seat.
- Earlier versions are not recorded here; see the git history under `crates/fleet-proto`.
