# Hardpoint: protocol contract (draft v1)

**Status:** DRAFT, not frozen. This contract is frozen once the MFD-style screens land, since they add page messages. The app must satisfy it, and the contract tests check it; the Stream Deck plugin's bus client follows it at the version it pins.

**Changelog**
- 2026-12-22 (0.4.2, broken tiles): `widgets.get`, `widgets.reload` and the `widgets` push add `faults` (`{ widgets, files, looks, pressTypes }`, each by id `{ file, key, reason, kept? }`, `kept` being `last-good` or `built-in`; with no `kept` the tile is broken) and `filesRead`. A file that is there but does not load, or loaded before and is gone (a new load report line, "is not there any more"), breaks what it gave; a broken widget's `widget.press` is refused with "<id> is broken, so it sends nothing: <file>: <reason>". A player's file never breaks a shipped id. Bus unchanged.
- 2026-12-22 (0.4.2, themes as JSON): the built-in themes are JSON files read with the catalog (beside the exe, else built in, last good on a mistake), a player may add `themes/<id>.json`, and Reload files reads both; the `themes` push adds `files` and `unread`. Bus unchanged.
- 2026-12-22 (0.4.2, bezel sequence hold): the `dashboard` push carries `holdSequences`, the sequences whose press holds (their own `hold`, else their steps' actions'), and is sent again after any sequence change. A bezel button bound to one is held 1.5 s like a board button, timed by the page or app, then sends `run` with `confirmed: true`; no `hold.start` is sent for it. Bus unchanged.
- 2026-12-22 (0.4.2, hold in JSON only): a bezel button and a board widget carry no hold of their own; one saved with `hold` or `options.hold` by an earlier 0.4.2 build loads with it dropped, and `holdButtons` and `holdBezelButtons` count by the action's JSON. A sequence may carry `hold` (true or false) over the default from its steps. Hold is the narrowest `"hold"` key in the JSON: a press's, then its widget file's, then the action's in actions.json. Bus unchanged.
- 2026-12-22 (0.4.2, hold option): a bezel button may carry `hold` (Hold to press) as a board widget carries `options.hold`, and `holdBezelButtons` counts by it. A confirm-group action holds because the shipped actions file marks it, so an actions file may say `"hold": false`; a sequence step that resolves to a confirm-group action is still refused with `needs-confirm`. Bus unchanged.
- 2026-12-22 (0.4.0, import holds): the import summary's `confirmButtons` and `confirmBezelButtons` are now `holdButtons` and `holdBezelButtons`, and count every action that needs a hold (the confirm group, and any action not yet reviewed), not only the confirm group. Bus unchanged.
- 2026-12-22 (0.4.0): the app is 0.4.0, so `build.version` and the fleet software string read 0.4.0; `build` no longer has `test` (no build names itself a test build). 0.3.0 was never published.
- 2026-12-21 (bus holds): the bus `welcome` adds `confirmGroup` and `reviewedActions`, and each `actions` entry adds `needsHold`, the same as the portal's `dash.get` and `catalog`, so a bus client such as the Stream Deck plugin knows which presses need a hold. Additive on bus version 1: a client that does not know the fields ignores them. Pages unchanged.
- 2026-12-20 (0.3, contract catch-up): no wire change; this document now lists what earlier builds already send: the widget library looks per kind (table below, from 2026-12-20, `pages/looks-library.js`), `lookOnlyFor` with `gear-tile` and `doors`, `name` and `derivedName` on `ShipView` and `shipName` on `BoardInfo` (friendly ship names, 2026-11-22), and a ship dashboard named by the ship's short name (`Drake Corsair`). Bus unchanged.
- 2026-12-20 (0.3, grid rows): a tab's `rows` follows its widgets, as `columns` does; the service sets it and no longer reads a saved value or refuses one out of range, and the page has no Min rows field. 0.2 files load unchanged otherwise. Bus unchanged.
- 2026-12-20 (0.3, build): the dashboard push has `build` (`{ version, commit, builtAt, time, test, label }`). `dash.export` names the file for the dashboard (`Hardpoint dashboard - <name>.json`) and stamps it with `build` (`{ version, commit, builtAt }`) after `schemaVersion`; an import reads the stamp and sets `newerBuild` when the file comes from a newer build. Bus unchanged.
- 2026-12-20 (0.3, Share to CIC in Hardpoint): new page messages `cargo.loaded`, `cargo.share`, `cargo.unshare`, `fleet.ask` and `fleet.askReply` (section 2a); the `cargo` push adds `board` and, per own entry, `board` (share state) and per item `loaded`. `cargo.json` adds `board` (the share state, the location tick and whether the first-press text was read) and per item `loaded`; a file without them loads with nothing shared. Hardpoint offers `contracts` and `ask` and uses them only where the welcome lists them. Bus unchanged.
- 2026-12-22 (0.4.1, owner away): fleet-proto 0.6.1, protocol 2.2 unchanged: `contractShare` from the relay may carry `awaySinceMs` while the owner's link is down (section 4.13); a side before 0.6.1 ignores the field. The card is the link's heartbeat: a CIC relay closes an attached connection silent for 30 s (section 4.13, Owner away). No new message or capability. Bus unchanged.
- 2026-12-20 (0.3, contract board): fleet-proto 0.6.0, protocol 2.2: the `contracts` and `ask` capabilities and their messages (section 4.13), sent only where the welcome lists them. Bus unchanged.
- 2026-12-20 (0.2, crew through CIC): Hardpoint offers `crew` to a CIC relay too and shares a ship through one whose welcome lists `crew` (section 4.12); against a relay that does not, nothing crew is sent and the picker says the relay needs an update (a peer-to-peer session works). Fleet wire protocol 2.1 unchanged. Bus unchanged.
- 2026-12-19 (0.2, Cargo and Map tabs): new page messages `cargo.*` (section 2a, Cargo and Map tabs) and a `cargo` push after `dash.get` and on every change. A companion's page may send every `cargo.*` message; the ledger and plans stay on the PC running Hardpoint. Bus unchanged.
- 2026-12-19 (0.2, contract inputs): new page messages `contract.inputs.get`, `contract.inputs.set` (`readGameLog`, `screenshotCapture`, `gameWindowTitle`), `contract.parseText` (`text`, up to 64 KiB), `contract.capture`, `contract.readPicture` (`picture`, base64, within the 1 MiB message cap) and `contract.answerTracked` (`entry` or null). A read answers `{ read: { page, found, total, foundText } }` (parsed fields only) or `{ problem, text, offerPaste }`. A companion's page may capture and parse (the host captures; only parsed fields cross the relay) but may not send `contract.inputs.set` or `contract.readPicture`. Bus unchanged.
- 2026-12-19 (0.2): the catalog's `gameActions` carry `holdable`, and list the game's 191 actions (5.0) while the game is closed; push-to-talk is never listed. The bus `actions` call answers the same list. New page messages `game.get`, `game.set` (`address`, `passphrase`, `installFolder`) and `game.find`, and a `gameConnection` push after `dash.get` and on every change; it never carries the passphrase, and a companion's page may not set it. New values for the 5.0 telemetry (`location.*`, `quantum.*`, `actor.operator_mode`, `actor.crime_stat`, `contract.*`, `game.*`). fleet-proto 0.5.0 adds `location.place` (section 4.9).
- 2026-11-23 (r19): `dash.addTab` takes `theme` (the theme in use), `dash.setTheme` `null` stores `rsi`, and new page messages `fleet.layout.get` and `fleet.layout.save` with the `fleetLayout` push keep the Fleet tab's layouts (`fleet-layout.json`: the CIC Live board's layout format, schema 3, checked by the same rules). Dashboards get square cells of a fixed size: `dash.setCell`, and `cell` on a dashboard (in the file, the export and the import). Bus unchanged.
- 2026-11-23: bus capability `fleet.status` (section 1, Fleet status), additive on bus version 1: a read-only reader gets `fleet.status` pushes with the roll-ups, who is down and each visible member's state, and may call only `fleet.status`. A CIC event and a peer-to-peer session (no structure: the session, then the viewer's own groups) are both covered. Other clients unchanged.
- 2026-11-23 (r18): `relay.mode` `relay` before pairing is kept as `relayAfterPairing` in the `relay` push, and the next pairing turns relay mode on, instead of being refused.
- 2026-11-23: relay mode (section 5, relay protocol 1): Hardpoint on the game PC dials a paired companion over TLS and runs each companion page as a portal session there. Pairing is SPAKE2 on an 8-digit code bound to the TLS exporter; relay keys are pinned and separate from the fleet key. New page messages `relay.*` and the `relay` push (section 2, Relay). Over the link, `press`, `hold.start`, `set`, `mode` and `run` carry `sentAt`, and a companion's `dash.setPlacement` and `dash.setBezel` are refused. Local pages unchanged. Bus unchanged.
- 2026-11-23: Hardpoint shows the event's structure and cards only; seats, roles and units are changed in the CIC portal. The page messages `fleet.change` and `fleet.moves` are gone (a page that sends one gets the unknown-message error), the `fleet` push drops `mayChange` for `commander` and adds `eventUrl`, `link` drops `changeProblem`, and a fleet ref adds `portal`. The panel reads the `portal` parameter a CIC relay adds to its connection string (https only) and keeps it in `fleets.json`; it links to `<portal>/events/<event id>` as "Open in CIC". The app bridge adds `openUrl`. The fleet wire protocol is unchanged (Hardpoint never sends `change`). Bus unchanged.
- 2026-11-23: the fleet panel sends no event with a new general connection code, so the relay offers the open events again even to a Hardpoint that joined one before; a reconnect by key still sends the event joined last. A CIC relay refused before it was ever joined is no longer kept in `fleets.json` or the fleet list. Bus unchanged.
- 2026-11-23: the `fleet` push's `UnitNode` adds `fighter`: a squadron's ship is drawn as its Pilot's own card with the Copilot's under it, `shipCard` is null there, and its roll-up counts Pilots. Bus unchanged.
- 2026-11-23: fleet-proto 0.4.1, no wire shape change (section 4.10): a seated member whose own card is DOWNED or DEAD is no longer a ship card source; with no other source a fresh DOWNED or DEAD Pilot stays the source, and the panel shows the ship card in the source's own state rather than UP.
- 2026-11-23: the fleet panel is a fleet-proto 0.4.0 client. It takes CIC connection codes (`connect`, the event choice, refusal hints), knows the player by `joined.member`, and draws the unit tree. The `fleet` push adds `tree`, `unassigned`, `placed`, `mayChange`, `me.key`, and on members `ship` and `sourceLabel`; `link` adds `hint`, `choices` and `changeProblem`; a fleet ref adds `hosted`; `wings` and `groups` become a summary in the event layout. New page messages `fleet.choose`, `fleet.change` and `fleet.moves`. `fleets.json` adds `hosted` and `eventId`. Bus unchanged.
- 2026-11-22: fleet wire protocol 2.0 (`crates/fleet-proto` 0.4.0), now written out in section 4: CIC accounts (member ids, `connect` with connection tokens, the event choice, refusal codes), the unit tree (fleet, wing, ground, squadron, ship, squad) and its roles replacing wings and groups, Unassigned members, relay-built ship cards, and the card fields `ship.class`, `ship.crew_role` and `ship.seat`. The `fleet` push's `Role` and grant scopes follow the new names; the panel still draws two levels (top units of groups) until the client draws the tree. Bus unchanged.
- 2026-11-22: the fleet demo is gone; the fleet panel is a real fleet client. The `fleet` push now goes to every dashboard page after `dash.get` and drops `demo` and `admiral` for `me`, `link`, `sharing`, `layout`, `admiralAllowed` and `wings`. New page messages `fleet.join`, `fleet.connect`, `fleet.leave`, `fleet.consent` and `fleet.preview`. The fleet wire protocol (`crates/fleet-proto`) is at 0.2.0. Bus unchanged.
- 2026-11-22: the app is named Hardpoint. The settings folder moves to `%APPDATA%\Hardpoint` (`$XDG_CONFIG_HOME/hardpoint` on Linux), copied once from `sc-key-emulator`, which is kept as a backup. The bus file stays at `sc-key-emulator/bus.json`, where the Stream Deck plugin looks. No wire change. The app's bus client label is `hardpoint`.
- 2026-11-22: moved out of the Stream Deck plugin repo into this repo, which now owns it. The schema is `schema/sc_game_telemetry_v1.proto`. No wire change: the bus stays version 1; the plugin pins a copy of this file with the commit it follows.
- 2026-11-22: app is API only; keybind functions removed; plugin keeps its own keybinds. The Rust service drops the bus `keybind` push and `keybind.result`, the page `keybind` message, `keybinds` in the `dashboard` push, `keys` in the `values` push, the `keybind` widget kind and bezel bind, and the `pips` (power) and `controls` (shields) looks. A stored dashboard that still has them loads without them (below, Validation).

**Scope:** three protocols local to one PC, plus the relay between a game PC and its companion (section 5), and the fleet wire protocol (section 4). Every message is a single JSON object in one WebSocket text frame, with UTF-8 strings.

| Protocol | Who talks | Where |
|---|---|---|
| Bus | Stream Deck plugin (and any other process) to the control service | WebSocket on 127.0.0.1, port from the bus file |
| Portal | Portal page to the service | `ws://127.0.0.1:47520/portal` |
| MFD (current, to be replaced by the screens) | MIP pages to the service | `ws://127.0.0.1:47520/mip` |

**Source of truth:** the Rust crates: `crates/sc-service/src/bus.rs` (the bus), `crates/sc-core/src/engine/` (Result, SequenceProgress, Sequence, Step) and `crates/sc-game/src/types.rs` (GameAction, LinkStatus, TriggerStatus). Where this document and the code disagree, that is a bug in one of them.

## Shared types

```ts
type LinkStatus = 'live' | 'waiting' | 'idle';
type TriggerStatus = 'OK' | 'UNKNOWN_ACTION' | 'MAP_INACTIVE' | 'RATE_LIMITED' | 'FAILED'
  | 'HOLD_NOT_ALLOWED' | 'FILTERED' | 'UNSPECIFIED' | 'UNREACHABLE';
type GameAction = { name: string; category: string; holdable: boolean };

type Result =
  | { ok: true; status: 'done' | 'already' | 'sent' | 'skipped' }
  | { ok: false; status: 'stale' | 'not-in-vehicle' | 'needs-confirm' | 'aborted-sequence' | 'unknown' | 'game' | 'timeout';
      game?: TriggerStatus; message: string };

type Step =
  | { kind: 'set'; toggle: string; to: 'on' | 'off'; timeoutS?: number }
  | { kind: 'mode'; to: 'NAV' | 'SCM'; timeoutS?: number }
  | { kind: 'action'; action: string }
  | { kind: 'pause'; seconds: number };
type Sequence = { id: string; name: string; steps: Step[]; builtIn?: boolean; hold?: boolean };   // hold: over the default from its steps

type SequenceProgress = { id: string; name: string; step: number; of: number;
  status: 'running' | 'done' | 'failed' | 'aborted'; message?: string; unconfirmed?: number; skipped?: number };
```

**Limits:**
- Steps: at most 20 per sequence.
- Names: at most 40 characters.
- `seconds` and `timeoutS`: greater than 0 and at most 60 (the editors offer 0.5 steps).
- Confirm-group actions are never allowed in a sequence.

**Frames:** game frames are the decoded `TelemetryStreamResponse`:
- field names in snake_case, as in the schema;
- enums as their names;
- 64-bit integers as strings;
- a field is absent unless set on the wire;
- a proto3 `optional` field is present when set, even if zero.

## 1. Bus (version 1)

**Bus file.** After binding, the server writes `{ port, token, pid, version }`. Clients find the service by this file.

**Handshake.** The client's first message must be `hello`:
- `{ type: 'hello', token, version: 1, client: string, capabilities?: string[] }`
- `capabilities` is optional and additive: a client without it is served as before, and an unknown entry is ignored. The service acts only on `'fleet.status'` (below, Fleet status). The Stream Deck plugin may still send `'keys'`; it is ignored, and the service never asks a client to press a key (the plugin keeps its own keybind actions).

The server answers with one of:
- `{ type: 'welcome', sections: [{ name, value, ageMs }], link: LinkStatus, running: SequenceProgress | null, confirmGroup: string[], reviewedActions: string[] }`
- `{ type: 'refused', reason }`, after which it closes.

The token is compared in constant time. A message over 1 MiB closes the connection.

**Holds.** A press holds (sent with `confirmed: true` after the client's own press-and-hold) when its action's hold option says so (decision J): the player's actions file, else the shipped one, which marks the confirm group. A widget or press may say otherwise, and the service sends a plain press as it comes. Each `actions` entry says the action's default in `needsHold`. A client must treat an action as needing a hold when a service older than these fields leaves them out and the action is not in the client's own reviewed list.

**Pushes,** server to client, after the welcome:

| Message | When |
|---|---|
| `{ type: 'state', frame }` | Each game frame |
| `{ type: 'link', status }` | The link status changes |
| `{ type: 'progress', progress: SequenceProgress }` | A sequence advances |

**Calls,** client to server: `{ type: 'call', id: number, call }`. The server answers `{ type: 'result', id, result?, error? }`. `error` means the call itself was malformed.

| `call` | `result` |
|---|---|
| `{ op: 'press', action, confirmed? }` | Result |
| `{ op: 'set', toggle, to }` | Result |
| `{ op: 'setMode', to: 'NAV' \| 'SCM' }` | Result |
| `{ op: 'runSequence', id }` | SequenceProgress (final) |
| `{ op: 'abort' }` | boolean |
| `{ op: 'actions' }` | `(GameAction & { needsHold: boolean })[]` |
| `{ op: 'sequences.list' }` | Sequence[] |
| `{ op: 'sequences.save', sequence }` | string[] (reasons refused; empty = saved) |
| `{ op: 'sequences.remove' \| 'sequences.reset', id }` | boolean |
| `{ op: 'sequences.duplicate', id }` | Sequence \| null |
| `{ op: 'sequences.moveStep', id, from, to }` | boolean |

### Fleet status (`fleet.status`, Rust service only)

A hello whose `capabilities` include `'fleet.status'` makes the client a read-only fleet status reader, such as the Hardpoint Fleet Status Stream Deck plugin (`streamdeck/`). It sees what this viewer's own fleet panel sees, filtered the same way by their role:
- the welcome is `{ type: 'welcome', sections: [], link, running: null }`;
- then `{ type: 'fleet.status', status: FleetStatus }` at once, and again whenever the status changes (checked on every fleet change and every second, since cards go OFFLINE with time alone);
- no `state`, `link` or `progress` pushes, and the service does not follow the game for it;
- the only call answered is `{ op: 'fleet.status' }`, with a FleetStatus as `result`; any other call gets an `error` and does nothing.

```ts
type Status = 'UP' | 'DOWNED' | 'DEAD' | 'RESPAWNED' | 'OFFLINE' | 'UNKNOWN';
type Rollup = { total: number; up: number; downed: number; dead: number; offline: number; unknown: number; text: string };

type FleetStatus = {
  link: 'none' | 'connecting' | 'online' | 'offline' | 'refused';
  event: { id: string; name: string } | null;
  placed: boolean;
  scopes: FleetScope[];
  members: FleetMember[];
};
type FleetScope = {
  id: string;          // 'fleet', 'unit:<unit id>' or 'group:<group id>'
  name: string;
  kind: string;        // 'Event' or 'Fleet' for the whole fleet, else the unit kind ('Wing', 'Squadron', 'Ship', ...) or 'Group'
  depth: number;       // 0 for the whole fleet
  open: boolean;       // false: the viewer's role does not cover it; nothing is counted
  rollup: Rollup;
  down: { member: string; handle: string; status: 'DOWNED' | 'DEAD' }[];
};
type FleetMember = { member: string; handle: string; status: Status; health: number | null; me: boolean };
```

- **Not online** (`link` is not `'online'`): `event` is null, `placed` false, and `scopes` and `members` are empty.
- **Event layout:** `scopes` is the whole event (the panel's event roll-up, every seat), then every unit of the panel's tree in tree order, depth first. A unit above the viewer's own is listed with `open: false`. A unit's roll-up and `down` count the members its panel roll-up counts. `members` lists the cards received (ship cards left out), then the leads and seats of the open units with no card yet, as `OFFLINE`.
- **Unassigned** (`placed` false): one scope, the whole event, counting only the viewer's own card; `members` is that card only.
- **No event structure** (a peer-to-peer host sends none, section 4.1): `event` is the session `joined` named (a host's `<handle>'s fleet`), or null before it; the whole session (every card received, named after it, `kind` `'Fleet'`), then the viewer's own groups as `group:` scopes (Ungrouped left out). A member the roster no longer lists (removed or kicked) is dropped from both at once.
- `member` is the member id (stable, unlike the handle). `health` is `char.health` from 0 to 1, when the member shares it and this viewer shows it.

## 2. Portal

**Page.** `GET /` and `GET /portal` serve the page:
- the per-launch token is injected in place of `__TOKEN__`;
- headers: `cache-control: no-store`, `x-frame-options: DENY`, `content-security-policy: frame-ancestors 'none'`, `x-content-type-options: nosniff`.

**WebSocket upgrade:**
- at `/portal`;
- the Origin must be `http://127.0.0.1:<port>` or `http://localhost:<port>`.

**Handshake.**
- The first message, within 5 s: `{ type: 'hello', token, client: string }` (client is at most 64 characters).
- A wrong or late hello closes the connection.

**Pushes,** server to page:

| Message | When |
|---|---|
| `{ type: 'status', status: StatusModel }` | At most every 200 ms; only when changed |
| `{ type: 'catalog', gameActions: [{ name, category, toggle: string \| null, confirm: boolean, holdable: boolean }], fromGame: boolean, toggles: [{ id, label }], values: [{ id, label }], sequences: Sequence[], defaults: Sequence[] }` | On connect, and after any `seq.*` or `catalog` message |
| `{ type: 'result', id, actor: string, result: unknown \| null }` or `{ type: 'result', id, error: string }` | For each page message |
| `{ type: 'notice', tone: 'bad', text }` | A non-run action was refused |

**Page messages,** each `{ id: number, type, ... }`. They run in order per page, except that `run` does not block the next message.

| `type` | Fields | Notes |
|---|---|---|
| `press` | `action, confirmed?` | `confirmed` counts only after a `hold.start` for the same action 1.5 s to 10 s earlier, timed by the service; otherwise `needs-confirm` |
| `hold.start`, `hold.end` | `action` | Starts or cancels a hold |
| `set` | `toggle, to` | |
| `mode` | `to: 'NAV' \| 'SCM'` | |
| `run` | `sequence` (id) | |
| `abort` | | |
| `seq.save` | `sequence: Sequence` | |
| `seq.remove`, `seq.duplicate`, `seq.reset` | `sequence` (id) | |
| `catalog` | | Asks for the catalog again |

**Action cap:** `press`, `set`, `mode` and `run` are capped at 5 per second per page. Over the cap, the result is `{ ok: false, status: 'unknown', message: 'Too many actions ...' }`.

**StatusModel** is built by `crates/sc-service/src/portal/status.rs`. It holds `link, inShip, ship, flight[], power[], toggles[], masterMode, shields { level, faces[] }, hull, fuel[], cautions[], weapons[], vitals[], running`. Each reading is `{ label, text, tone, fraction? }`, with `tone` one of `ok | warn | bad | off | info | unknown`. The MFD-style screens will extend this model; the frozen version lists every field.

#### Relay (Rust service only)

A dashboard page this machine served gets `{ type: 'relay', ...RelayStatus }` after `dash.get` and on every change; a companion's page gets the companion's own, with `via: <game PC name>` while it is bridged (section 5). Companion pages on the game PC never get the game PC's.

```ts
type RelayStatus = {
  mode: 'off' | 'relay' | 'companion',
  state: 'off' | 'connecting' | 'up' | 'stopped' | 'listening',
  text: string,                 // one line, as the game PC's title bar shows it
  retryMs?: number,
  peer: { name, fingerprint, lastAddress?, pairedAt } | null,   // the paired machine
  name: string, fingerprint: string, version: string,           // this machine
  port: number, addresses: string[],                            // where a companion listens
  pairing?: { code?: string, leftMs: number, failures: number, burned: boolean,
              pending?: { name, fingerprint, lastAddress } },   // companion, while a code is shown
  notice?: string,
  relayAfterPairing: boolean,   // relay was chosen before a companion was paired
}
```

| `type` | Fields | Answer, notes |
|---|---|---|
| `relay.status` | | `RelayStatus` |
| `relay.mode` | `mode` | `{ problems }`; saved in `app-settings.json`. `relay` before a companion is paired sets `relayAfterPairing` instead, and the next successful `relay.pair` turns relay mode on |
| `relay.pair` | `address, code` | Game PC: `{ problems, peer? }`, once the companion's user pressed Pair (up to 2 min; it does not block the page's other messages) |
| `relay.connect`, `relay.disconnect` | | Game PC, in relay mode |
| `relay.address` | `address` | Game PC: where the companion is now |
| `relay.code`, `relay.cancel` | | Companion: show a new code, or stop pairing |
| `relay.accept` | `pair: boolean` | Companion: Pair or Cancel for the game PC that proved the code |
| `relay.unpair` | | `{ problems, removed }`; closes any link |
| `relay.rename` | `name` | The paired machine's name, as shown here |

On a companion `relay.*` is answered by the companion and never crosses the link; every other message is answered `error: 'Not connected to the game PC'` while there is no link.

### 2a. Dashboard (draft, D1 to D3, R6 themes)

The dashboard page uses the same WebSocket, hello, rate cap and hold as the portal. Its widgets press, set, change mode and run sequences with the portal's own `press`, `hold.start`, `hold.end`, `set`, `mode` and `run` messages, so every action takes the same path.

**Page.** `GET /dash` serves the dashboard; `GET /dash?tab=<id>` shows that one tab with no tab bar; `GET /dash?tab=<id>&kiosk=1` is a detached tab (below), with `&fs=1` when it should go full screen. Token and headers as for `/portal`. `GET /vendor/<path>` serves files from `public/vendor` only (the grid library, and the Barlow Semi Condensed font as `font/woff2`), and 404 for anything that resolves outside it. The Rust service puts the built-in themes' colours into `/dash` (below).

**Pushes,** server to page, only after the page has sent `dash.get`:

| Message | When |
|---|---|
| `{ type: 'dashboard', dashboard: Dashboard, kinds, lookOnlyFor, lookValues, lookActions, leverSize, lampValues: string[], confirmGroup: string[], holdActions: string[], holdSequences: string[], limits }` | After `dash.get`, and to every open dashboard page whenever the dashboard changes |
| `{ type: 'themes', builtIn: Theme[], user: Theme[], defaultTheme: 'rsi', colorTokens: string[], bases: string[], fonts: string[], bars: string[], limits: { themes: 20, name: 40 } }` | Rust service only. After `dash.get`, before the `dashboard` push, and to every open dashboard page whenever a user theme changes |
| `{ type: 'time', time: { zone: 'auto' \| string, clock: '24h' \| '12h' }, zones: string[] }` | Rust service only. After `dash.get`, and to every open dashboard page whenever the time settings change. `zones` is the IANA names `time.set` accepts (tzdata's `zone.tab` and `UTC`) |
| `{ type: 'ports', sent: 'v_lock_all_ports' \| 'v_unlock_all_ports' \| null }` | Rust service only. After `dash.get`, and to every open dashboard page when a port lock press from a page or a bus client (section 1) is taken by the game connection. The last one sent, kept in memory only: `null` until one is sent and again after the service restarts. A refused press changes nothing |
| `{ type: 'values', link, inShip, running: SequenceProgress \| null, values: Record<id, ValueEntry>, toggles: Record<id, ToggleEntry>, shieldFaces: Reading[], weapons: WeaponsEntry, config: ConfigRow[], ship: ShipView \| null, support: Record<id, SupportEntry>, recording?: true }` | At most every 200 ms; only when changed; also when `recording`, `ship` or `support` changes. `ship` and `support` are Rust service only (below, "Ship-aware controls and dashboards") |

- Rust service only, in the `dashboard` push: `board`, `dashboards`, `switchOnShipChange`, `pinned`, `generic`, `greyable`, `fileProblem` and `limits.dashboards` (below, "Ship-aware controls and dashboards").
- `recording` (Rust desktop app only): `true` while the app records telemetry (tray: Record telemetry, or `--record`); absent otherwise, and never sent by the TS service or the standalone Rust service. The status strip shows REC while it is true.
- `kinds`: per widget kind, `{ name, looks: string[], binds: BindKind[], size: { w, h }, min: { w, h } }` (the first look is the default; `size` is the starting size, `min` the smallest).
- `lookOnlyFor`: looks drawn for one toggle only, `{ lever: 'gear', 'gear-tile': 'gear', doors: 'door_locks' }`. `leverSize`: the lever's starting size, `{ w: 2, h: 4 }`.
- `lookValues` (Rust service only): readout looks drawn for some values only, each with its starting size, `{ arc: { size: { w: 3, h: 3 }, values: ['actor.health', 'actor.oxygen', 'actor.hunger', 'actor.thirst', 'ship.hull', 'ship.shields'] }, dial: { size: { w: 3, h: 3 }, values: ['ship.g_force', 'actor.pressure'] }, compass: { size: { w: 4, h: 4 }, values: ['ship.heading'] } }`.
- `lookActions` (Rust service only): action button looks drawn for some actions only, each with its starting size: `atc-framed`, `atc-teal` and `atc-line`, each `{ size: { w: 3, h: 3 }, actions: ['v_atc_request', 'v_atc_loading_area_request', 'v_toggle_docking_request'] }`. The game does not report traffic control's answer; the looks show only that a request was sent.
- `limits`: `{ columns: 24, maxColumns: 96, minRows: 4, maxRows: 48, tabs: 20, widgets: 200, label: 40, displayLabel: 100, gamepadId: 200, bezelButtons: 64, buttonIndex: 127 }`. `holdMs`: 1500, the service's hold time for a confirm-group action. `build`: this build, `{ version, commit, builtAt, time, label }` (`builtAt` UTC as `YYYY-MM-DDTHH:MMZ`, `time` as people read it), shown in Settings > This build. The window title is the app's name alone.
- `ValueEntry`: the core's ValueView (`id, label, short, unit?, freshness, text, fraction?, on?`) plus `tone` and `lamp`.
- `ToggleEntry`: `{ id, label, action, state, tone, on? }` (as the portal's toggle tiles) plus `lamp`, `movingTo?` and `click`.
  - `movingTo`: present while the game reports the toggle moving: `true` deploying, `false` retracting (gear and VTOL). The lever shows MOVING from it.
  - `click`: what a click on a widget for this toggle sends, as a page message: `{ type: 'set', toggle, to }` with the opposite of the known state (while moving, the opposite of where it is going), or `{ type: 'press', action }` with the game's own toggle when the state is not known. Every toggle look (button, switch, lever) and the power and configuration widgets send it unchanged.
- `shieldFaces`: one `Reading` (`{ label, text, tone, fraction? }`) per entry of the game's `shields.faces[]`, labelled `Face 1` and up; empty when not in a ship or not reported. Which index is which side is not checked in game yet.
- `weapons`: `null` while the game sends no fresh weapons section, else `{ preset: string, rows: { name: string, powered?: boolean, ready?: boolean }[], countermeasures: { type: string, amount: number }[] }`. `powered` and `ready` are the game's `is_powered` and `ready_to_fire`, left out when not sent; names are cut to 40 characters; `type` drops the `COUNTERMEASURE_TYPE_` prefix (`DECOY`, `NOISE`). The page escapes every string.
- `config`: the in-game Configuration pages as rows `{ id, group: 'Flight' | 'HUD' | 'Gunnery', label, text, on?, click? }`, in this order: `coupled`, `gsafe`, `flight.cruise`, `flight.gravity_compensation`, `flight.speed_limiter`, `flight.boost_disables_gsafe`, `hud.advanced_scm`, `hud.advanced_nav`, `hud.advanced_labels`, then the seven `weapons.*` settings. `click` is present only where the game has an action: `coupled` and `gsafe` (the `decoupled` and `gsafe` toggles' `click`) and `hud.advanced_scm` and `hud.advanced_nav` (`{ type: 'press', action: 'v_flight_advanced_hud_toggle' }`; which of the advanced HUD settings the game toggles is not checked).
- `lamp`: `nominal | off | minor | minor-flash | major | major-flash | on | unknown`. Cautions map the game's annunciator state one to one; on/off values and toggles give `on` or `off`; no data gives `unknown`.

**Page messages,** each `{ id, type, ... }`, answered with `result` as for the portal. A refusal also sends a `notice` with the reasons.

| `type` | Fields | `result` |
|---|---|---|
| `dash.get` | | Dashboard (and starts the pushes above) |
| `dash.saveTab` | `tab: Tab` | string[] (reasons refused; empty = saved). Adds the tab when its id is new |
| `dash.addTab` | `name?`, `theme?` | `{ problems: string[], tab?: Tab }`. `theme` is the theme in use where the tab was added: the new tab keeps it as its own when the dashboard's theme is another |
| `dash.removeTab`, `dash.duplicateTab` | `tab` (id) | `{ problems, tab? }`. A dashboard's last tab cannot be removed, and the Fleet tab (`@fleet`) is no dashboard tab. The editor's Delete tab asks first, and takes unsaved changes with it |
| `dash.moveTab` | `tab` (id), `to` (index) | `{ problems }` |
| `dash.resetStarter` | | `{ problems, tab? }`: the Main tab back as shipped |
| `dash.export` | | `{ name, text }`: the dashboard file as JSON text, with `build` (`{ version, commit, builtAt }`) after `schemaVersion`; `name` is `Hardpoint dashboard - <dashboard name>.json` |
| `dash.import` | `text, confirm?` | `{ applied: boolean, summary: ImportSummary }` |
| `dash.setPlacement` | `tab` (id), `placement: Placement \| null` | `{ problems, tab? }`. `null` forgets the display |
| `dash.setBezel` | `tab` (id), `bezel: Bezel \| null` | `{ problems, tab? }`. `null` clears every button |
| `dash.setCell` | `cell: 48 \| 64 \| 72 \| 80 \| 96` | `{ problems }`. The dashboard's square cell size in px, saved at once. A dashboard without one (`cell` left out of the `dashboard`) uses 72; the grid is the tab's columns and rows (at least 24 cells wide) and scrolls, it never rescales with the window. `limits` in the `dashboard` push adds `cells` and `defaultCell` |
| `dash.setTheme` | `theme: string \| null` | `{ problems }`. Rust service only. The dashboard's theme by name; `null` goes back to RSI and stores `rsi`, so the stored theme is the one shown. Saved at once. The page writes the default this way when a dashboard has no known theme stored |
| `time.set` | `time: { zone, clock }` | `{ problems, time }`. Rust service only. How the dashboard shows times: `zone` is `auto` (the computer's zone) or a name from the `time` push's `zones` (64 characters at most), `clock` is `24h` or `12h`; default `auto` and `24h`. Kept as `time` in `app-settings.json` in the settings folder, its other keys kept. The page formats with `Intl.DateTimeFormat` and the zone's abbreviation (`22 Nov 2026, 16:35:12 MST`); fleet cards show the clock time of their last update with the age |
| `theme.list` | | Rust service only. The `themes` push body, without `type` |
| `theme.duplicate` | `theme` (id, built-in or user), `name?` | `{ problems, theme? }`. A new user theme copied from `theme`, named `name` or `<name> copy` (then `copy 2` and up), with the next free id `theme-<n>` |
| `theme.save` | `theme: Theme` | `{ problems, theme? }`. Changes an existing user theme: colours, choices and name (a rename is a save). The base cannot change |
| `theme.remove` | `theme` (id) | `{ problems }`. Removes a user theme and drops every reference to it from the dashboard and its tabs, so they fall back |

`dash.saveTab` changes a tab's layout (name, rows, widgets) and keeps its stored `placement` and `bezel`; only `dash.setPlacement` and `dash.setBezel` change those, so a window editing the layout never undoes a mapping learned in another. A new tab saved with `dash.saveTab` may carry both. `dash.duplicateTab` copies the bezel mapping but not the placement.

**Import is two steps.** The first `dash.import` only reads the file and returns the summary. A second `dash.import` with `confirm: true` and the same text replaces the dashboard; the service applies only a file whose summary it has already sent to this page. The text is at most 512 KiB.

```ts
type ImportSummary = { ok: boolean; problem?: string; newerVersion?: number; newerBuild?: string; tabs: number; widgets: number;
  skipped: string[]; unknownKinds: string[]; holdButtons: number;
  bezelButtons: number; holdBezelButtons: number };   // action buttons and mapped bezel buttons that hold: their own hold option, else their action's
```

**The dashboard file** (`dashboards.json` in the settings folder, and the export):

```ts
type Dashboard = { schemaVersion: 1 | 2; theme?: string; tabs: Tab[] };   // 2 when a tab has columns (below); theme: by name (Rust service only); RSI when left out
type Tab = { id: string; name: string; columns?: number; rows: number; widgets: Widget[]; placement?: Placement; bezel?: Bezel; theme?: string };   // columns 25 to 96, left out for 24; rows 4 to 48, the row below the lowest widget (0.3: a saved value is not read); theme: this tab's own, over the dashboard's
type Widget = { id: string; kind: WidgetKind; x: number; y: number; w: number; h: number; bind: Bind; look: string; label?: string; hideUnsupported?: true; reads?: string };   // hideUnsupported: Rust service only; reads (0.4.2, Rust service only): on a widget that shows values (never a switch, mode, action, list or sequence), the fleet member whose card it draws (their extras and single-value card fields, through this player's own catalog; every other value no data), left out for this game
type WidgetKind = 'lamp' | 'readout' | 'toggle' | 'action' | 'sequence' | 'mode' | 'status' | 'shields' | 'power' | 'weapons' | 'fuel' | 'config' | 'quantum' | 'contract' | 'ports';   // quantum, contract, ports: Rust service only
type Bind =
  | { kind: 'value' | 'toggle'; id: string; invert?: boolean }
  | { kind: 'action' | 'sequence'; id: string }
  | { kind: 'mode' | 'status' | 'shields' | 'power' | 'weapons' | 'fuel' | 'config' | 'quantum' | 'contract' | 'ports' };
type Placement = { displayLabel: string; fullscreen: boolean };   // the display by its name, never its number
type Bezel = { gamepadId: string; buttons: BezelButton[] };       // one game controller per tab
type BezelButton = { button: number; bind: BezelBind; label?: string };   // holds as its action's "hold" in actions.json says
type BezelBind =
  | { kind: 'action' | 'sequence'; id: string }
  | { kind: 'toggle'; id: string; to?: 'on' | 'off' }   // with `to`: set that state; without: as a widget click
  | { kind: 'mode'; to: 'NAV' | 'SCM' };
```

**Tabs wider than 24 columns (0.2).** A tab has 24 columns unless a widget was placed past them; then it keeps `columns` (25 to 96) and its widgets must fit `columns` x `rows`. The version is written from the tabs, per dashboard:

- A dashboard with every tab within 24 columns writes no `columns` and `schemaVersion: 1`, and `dashboards.json` stays at version 2: exactly what 0.1.1 writes and reads.
- A dashboard with a wider tab exports as `schemaVersion: 2`, and `dashboards.json` is written as version 3. 0.1.1 refuses that `dashboards.json` and leaves it unchanged (newer than it reads). Importing such an export into 0.1.1 shows the newer-version warning and lists each widget past column 24 as left out before the user confirms; 0.1.1 has no outright refusal of a newer export.
- This build reads dashboard version 1 and 2 and file version 2 and 3; `columns` is read in either. Moving the wide widgets back within 24 columns makes the tab, and so the dashboard, the old format again.
- The page: in use the grid is `columns` x `rows` at the cell size, and a smaller window scrolls. While editing it also fills the stage in whole cells and never ends short of a widget; dragging or resizing a widget toward the stage's edge (mouse or touch) scrolls, past the grid's edge grows it, up to 96 x 48, and the drop saves the new size. Since 0.3 `rows` follows the widgets as `columns` does, so the grid shrinks again when they move back; the service sets it from the widgets and does not read a saved value (0.2's "Min rows"), so 0.2 files load as they are.

The new tab fields and `theme` are optional, so the schema stays version 1; an older app reading a newer file leaves them out as unknown fields (the TS service lists `theme` as ignored).

| Kind | Binds | Looks | Smallest |
|---|---|---|---|
| `lamp` | value (a caution or an on/off value), toggle | `square`, `round` | 1 x 1 |
| `readout` | value | `number`, `bar`; `arc`, `dial`, `compass` for the values in `lookValues`; `column`, `trace`, `sweep`, `tape`, `state-tile`, `boost-meter`, `silhouette`, `zone-chips` (Rust service only) | 1 x 1 |
| `toggle` | toggle | `button`, `switch`, `lever` and `gear-tile` (the `gear` toggle only), `doors` (the `door_locks` toggle only) | 1 x 1 |
| `action` | action | `square`, `round`; `atc-framed`, `atc-teal`, `atc-line` for the actions in `lookActions` (Rust service only) | 1 x 1 |
| `sequence` | sequence | `push`, `square`, `round` | 1 x 1 |
| `mode` | mode | `selector` | 1 x 1 |
| `status` | status | `strip`, `session` (Rust service only) | 1 x 1 |
| `shields` | shields | `outline`; `combat`, `ring`, `facebars` (Rust service only) | 6 x 6 |
| `power` | power | `columns` (on/off per system; weapons, thrusters and shields set through the API); `pip-stack` (Rust service only; the game sends no pips) | 6 x 4 |
| `weapons` | weapons | `list` | 6 x 4 |
| `fuel` | fuel | `bars` | 2 x 3 |
| `config` | config | `list`, `tiles` (Rust service only) | 4 x 4 |
| `quantum` | quantum | `card` (destination, distance, arrival time and quantum fuel; Rust service only) | 4 x 2 |
| `contract` | contract | `card` (the tracked contract's title, giver, current objective, objectives done and time left; Rust service only) | 4 x 3 |
| `ports` | ports | `switch`: Lock sends `v_lock_all_ports`, Unlock sends `v_unlock_all_ports` after the 1.5 s hold (never `v_toggle_all_portlocks`); the game reports no port lock state, so its light shows the last command sent from any page or bus client (the `ports` push), in the armed style (Rust service only) | 3 x 2 |

**Removed keybind parts.** The `keybind` widget kind, the power `pips` look, the shields `controls` look and the `keybind` bezel bind were removed from the Rust service (the app is API only; the Stream Deck plugin keeps its own keybinds). A save that has one is refused with `the keybind button was removed, the app is API only (keybinds stay on the Stream Deck plugin)` (or `the pips look`, `the controls look`, `the keybind bind`). An import, and the service's own `dashboards.json` at start, leaves each out with the same reason in `skipped` (and in the service log for its own file) and keeps the rest; a removed kind is not listed in `unknownKinds`.

The switch and the lever set a state, like the button: a click sends the toggle's `click`. The lever shows UP, MOVING (from `movingTo`) and DOWN, and the middle when the state is not known.

**Validation** (save and import):
- ids are 1 to 40 of `a-z 0-9 _ -`; tab names and labels are 1 to 40 (labels 0 to 40) characters of plain text, with no `<`, `>` or control characters;
- every widget lies inside the grid, is at least its kind's smallest size, and no two overlap or share an id;
- a look in `lookOnlyFor` is only for that toggle (the lever and the gear tile on `gear`, the doors look on `door_locks`), a look in `lookActions` only for those actions, and a look in `lookValues` only for those values (`the dial look is for ship.g_force, actor.pressure only`);
- at most 20 tabs and 200 widgets per tab;
- binds are checked against the value ids, toggle ids, game actions (the game's list, the known actions, the confirm group, and actions already on the dashboard) and sequence ids. The TS service refuses every keybind bind (`keybind functions are not available yet`);
- looks are names from the table above; no other field is kept;
- a placement's `displayLabel` is 1 to 100 characters of plain text and `fullscreen` a boolean; there is no display number field;
- a bezel mapping's `gamepadId` is 1 to 200 characters of plain text; each button index is a whole number 0 to 127, used once; at most 64 buttons per tab; binds are checked against the same lists as widget binds; a button label is 0 to 40 characters of plain text.

A save is refused on any problem. An import (and the service's own file at start) keeps what it understands: a bad or unknown widget, a bad tab, a bad placement, a bad bezel button (or a whole mapping with no usable controller id) and any unknown field is left out and listed in `skipped`. A file with a newer `schemaVersion` imports the same way and sets `newerVersion`. A file whose `build` stamp is newer than this build (a higher version, or the same version built later from another commit) sets `newerBuild`, e.g. `0.3.1 (a1b2c3d 2026-12-21 08:00 UTC)`. A file with no `schemaVersion` or no readable tab is refused.

**Themes (R6, Rust service only).** A theme is a set of colour tokens and a few choices on a base. The base is a built-in (`rsi` or `drake`) and fixes the shapes, line weights, corners, title style, chevrons and per-widget skins (the Drake shield faces are straight bars, the RSI ones arcs), which the page draws from its own CSS and SVG. Skins ship with the app only; nothing in a theme is markup, CSS or SVG.

```ts
type Theme = { id: string; name: string; base: 'rsi' | 'drake'; colors: Record<ColorToken, string>;
  bars: 'segmented' | 'solid'; leadingZeros: boolean; font: 'condensed' | 'mono' | 'sans' };
type ColorToken = 'bg' | 'panel' | 'panel-2' | 'line' | 'fg' | 'dim' | 'faint' | 'value' | 'accent' | 'select' | 'select-fg'
  | 'title-bg' | 'title-fg' | 'bar' | 'ok' | 'warn' | 'bad' | 'off' | 'lamp-off-bg' | 'lamp-off-fg' | 'lamp-nominal-bg'
  | 'lamp-nominal-fg' | 'lamp-on-bg' | 'lamp-on-fg' | 'lamp-minor-bg' | 'lamp-minor-fg' | 'lamp-major-bg' | 'lamp-major-fg'
  | 'input-bg' | 'input-fg' | 'input-border' | 'input-placeholder' | 'input-focus';   // the input tokens may be left out: below
```

- **Built-ins:** `rsi` (dark slate, white condensed capitals, orange selected, yellow edge accents, segmented white bars, dimmed leading zeros, corner brackets, chevrons on the page title) and `drake` (monochrome amber, monospaced wide capitals, `// ` titles, dashed rules, the page title in a filled pale bar between `<` `>`, orange values, no leading zeros). They cannot be changed or removed in the app. Each is a JSON file (`pages/themes/<id>.json`, shipped beside the exe as `shipped/themes/`), a theme as `themes.json` keeps one with an optional `"format": 1`; a file there is used over the exe's copy, and one that does not read keeps its last good version (at start the copy built in), listed in the load report. Reload files reads them again and every open page and companion gets the `themes` push.
- **Theme files** (0.4.2): a player may add a theme as `themes/<id>.json` in the settings folder, at most 20, its `id` the file's name, never a built-in's or `theme-<n>` (the ids the app gives). The `themes` push lists them as `files: (Theme & { file })[]` and the ids of those that do not read as `unread` (a dashboard naming one keeps the name). `theme.save` and `theme.remove` refuse one ("<name> is read from themes/<id>.json: change the file and press Reload files, or duplicate it"); `theme.duplicate` copies it.
- **Fonts:** `condensed` is Barlow Semi Condensed (SIL OFL 1.1, vendored with its licence and sha256 in `public/vendor/barlow-semi-condensed`); `mono` and `sans` are system font stacks. No game font is used.
- **User themes** are kept by the Rust service in `themes.json` in the settings folder, `{ schemaVersion: 1, themes: Theme[] }`, at most 20, never in the dashboard file. A theme is made only by `theme.duplicate`; `theme.save` changes one.
- **Validation** (save, and `themes.json` at start, where a bad theme is left out and logged): only the fields above; `id` is 1 to 40 of `a-z 0-9 _ -` and not a built-in's; `name` is 1 to 40 characters of plain text (no `<`, `>` or control characters), unique without regard to case among all themes; every token is present (a missing `input-*` token is taken from the theme's own `bg`, `fg`, `line`, `dim` or `accent`) and is `#rgb`, `#rrggbb` or `#rrggbbaa` and nothing else (no names, functions, `url()`, `;`), kept in lower case; `base`, `bars` and `font` from the sets above; `leadingZeros` a boolean. Reasons read `colour <token> must be #rgb, #rrggbb or #rrggbbaa, not "<value>"`, `field "<name>" is not allowed`, `bars must be one of segmented, solid` and so on.
- **Theme names on the dashboard:** a dashboard or tab `theme` is a name, checked against the built-in and user themes (`unknown theme "<name>"`, or `the theme must be a theme name (1 to 40 lower-case letters, digits, - or _)`). A save is refused on either; an import leaves the name out and lists it (`Dashboard theme left out, ...`, `Tab "<name>": theme left out, ...`). The service's own file is read before the user themes are listed, so there only the form is checked.
- **An import cannot add a theme:** a `themes` field (or any theme definition) in a file is ignored and listed; only names of themes this app already has are kept.
- **Which theme a tab is drawn in:** its own, else the dashboard's, else `rsi`; a name that is not known (a removed theme) is passed over. A kiosk window draws its tab's theme. Removing a user theme also drops it from the dashboard and its tabs.
- **The page:** the service puts every built-in's colours into `/dash` as CSS rules `[data-theme="<id>"] { --<token>: <hex>; ... }` in place of the block between `/*__THEMES__*/` and `/*__END_THEMES__*/` (which holds the RSI colours for a service with no themes). The page sets a user theme's colours as custom properties on the body, after checking each is hex. Every colour in the page comes from these tokens.

**Detached tabs (D3).**
- **Detach** opens `/dash?tab=<id>&kiosk=1` in its own window, named `sc-dash-<id>` so a second detach reuses it. Where the browser has the Window Management API (`window.getScreenDetails`, Chromium and Edge, after a permission prompt), the page lists the displays by name, opens the window at the chosen display's position and size with the `fullscreen` window feature, and saves `{ displayLabel, fullscreen }` when "Remember this display" is ticked. A display with no name is not remembered, and two displays with the same name are reported, since a name cannot tell them apart. Without the API or the permission, the page opens a normal 1024 x 768 window and asks the user to drag it to the display and press F11; nothing is remembered.
- **Restore detached tabs** (on `/dash`, shown when a tab has a placement) looks up each placed tab's display by name and opens it there. A display that is not connected is listed as such; a window the browser blocks (many allow one new window per click) gets its own Open button.
- **The kiosk view** shows the tab in use mode only: no tab bar, no edit controls, the cursor hidden after 2 s without movement. It follows the dashboard pushes like any open page, so edits elsewhere show at once. With `fs=1` and the window not full screen, the first tap or click asks for full screen on the display the window is on (`requestFullscreen({ screen })` when the permission is already granted). Holding Escape, or the top left corner, for 2 s opens the kiosk menu: back to the tab, map bezel buttons, full screen, open the full dashboard, close the window.
- **Bezel buttons** arrive through the browser's Gamepad API, as on the MFD pages: the kiosk window watches the mapped controller (`gamepadId`) and reacts to the press edge of each mapped button. A press sends the message a widget click sends: `press` for an action, `run` for a sequence, `set` for a toggle with `to`, the toggle's pushed `click` for a toggle without `to`, and `mode` for master mode. The Rust app reads bezel buttons natively and sends the same messages on its own portal session. A confirm-group action is held: button down sends `hold.start`, the page sends `press` with `confirmed: true` after 1.5 s still held, and a release before that sends `hold.end`; the service times the hold as for the page.
- **Mapping** ("Map bezel buttons", in the kiosk menu and in the edit pane's tab settings): the first button pressed picks the controller; each press selects that button to map or change; Clear removes one, Clear all and Relearn remove every button (Relearn then takes the next controller pressed). Each change is saved at once with `dash.setBezel`.

> **Note, the Rust app (not built yet).** The Rust app will not use browser windows for detached tabs. It will open a native borderless window per placed tab, full screen on the display matched by its identity (the display name, and the EDID or device path where Windows gives one, rather than the display number, which Windows renumbers), created with the no-activate style (`WS_EX_NOACTIVATE`) so a touch or click on a MIP screen never takes focus from the game. It will read the same `placement` and `bezel` from the dashboard file, and may read bezel buttons from the controller directly rather than through a page.


#### Ship-aware controls and dashboards (SA1, SA2; Rust service only)

The TS service sends none of this; a page that gets no `board` shows no picker, and no `support` greys nothing.

**Greyed controls (SA1).** The service learns, per ship, which functions the stream reports:

- Only these fields can grey, each an `optional` field or a sub-message whose zero value is UNSPECIFIED (checked against `sc_game_telemetry_v1.proto` by a test): `flight.state.gear`, `vtol`, `transformation`; `flight.instruments.g_meter`; `doors.lock_state`; `master_mode.mode`; each of `annunciators.*`; and the IFCS `Availability` messages `ifcs_coupled`, `ifcs_esp`, `ifcs_g_safe`, `ifcs_proximity_assist`, `ifcs_cruise_mode`, `ifcs_gravity_compensation`, `ifcs_speed_limiter`. Plain scalars and bools (power, lights, fuels, speeds, the plain settings) never grey by absence: they show their value, 0 or OFF.
- An `Availability` that arrives without `enabled: true` greys at once: `{ state: 'unavailable', reason: 'not available' }`.
- A field that has not arrived after 10 s of fresh frames in this ship (stale time does not count) greys: `{ state: 'absent', reason: 'this ship does not report it' }`. A field that arrives is supported at once.
- `support` is keyed by the ids each field greys: the value ids (`ship.gear`, `ship.g_force`, `ship.g_force_max`, `ship.master_mode`, `caution.*`, `flight.cruise`, `flight.gravity_compensation`, `flight.speed_limiter`), the toggle ids (`gear`, `vtol`, `transform`, `door_locks`, `decoupled`, `esp`, `gsafe`, `proximity`), `mode` (the master mode widget) and the configuration row `coupled`. It is empty while not in a ship. `greyable` in the `dashboard` push lists these ids.
- A greyed toggle's `click` is always `{ type: 'press', action: <the game's toggle> }`, never set-to-state, so a switch or lever on it still works where the game has an action (the Corsair's wings). The page sends `v_master_mode_cycle` for a greyed master mode widget. Nothing is ever removed: greyed widgets are dimmed and hatched with `NOT ON SHIP` or `N/A` and the reason as a tooltip, unless the widget has `hideUnsupported: true`, which hides it in use (edit mode still shows it, marked `HIDDEN IN USE`) while its state is `absent`.
- **Learned support:** `ship-support.json` in the settings folder, `{ schemaVersion: 1, ships: [{ className, build: string | null, present: string[], absent: string[] }] }`, most recently seen last, at most 500 ships, a file over 256 KiB not read; anything unknown is left out and logged. A ship's learned `absent` greys from its first frame. It is keyed by the exact `class_name` and the game build: an entry for another build loses its `absent` list (its `present` stays) and is learned again.
- **The build key is not a game build number:** the stream has none. The service uses `actions-<16 hex>`, an FNV-1a 64 fingerprint of the game's own action list (`ListTriggerableActions`), asked once each time the stream goes live. It changes when a patch adds, removes or renames an action; a patch that only changes telemetry keeps it, and then a field that starts arriving still upgrades at once. When the game lists no actions, the key is `null` (class name only).
- `ShipView`: `{ manufacturer, model, className, name, derivedName, key, dashboard: string | null }`, while in a ship with a fresh report; `derivedName` is the name from the stream (the game's name when it is plain words, else the short maker and model from the class name, `Drake Corsair`) and `name` the one the user gave the ship in Settings, else `derivedName`; `key` is `<manufacturer> / <model>` from `ship.manufacturer` and `ship.model`; `dashboard` is the ship's own dashboard, when there is one.
- `SupportEntry`: `{ state: 'absent' | 'unavailable', reason: string }`. The Stream Deck plugin does not read it yet; the values push carries it so deck keys and widgets can agree later.

**Per-ship dashboards (SA2).** `dashboards.json` holds a list of dashboards (schema version 2):

```ts
type DashFile = { schemaVersion: 2 | 3; active: string; switchOnShipChange: boolean; dashboards: Board[] };   // the generic dashboard first
type Board = { id: string; name: string; ship?: ShipRef; theme?: string; tabs: Tab[] };                 // id 'generic' for the generic one, which has no ship
type ShipRef = { manufacturer: string; model: string; className?: string };                            // 0 to 60, 1 to 60, 0 to 100 characters of plain text
```

- **The page still sees one dashboard:** `dashboard` in the push, `dash.get`, `dash.export` and `dash.import` are the dashboard on screen in the version 1 shape. Every tab change acts on the dashboard on screen; a change naming a tab (`saveTab`, `setPlacement`, `setBezel`, `removeTab`, `duplicateTab`, `moveTab`) finds it in any dashboard, since tab ids are unique across dashboards (a clash on reading or importing is renamed `<id>-2` and up). At most 40 dashboards.
- **Migration:** a version 1 file is read as the generic dashboard; nothing is written on reading. The first change keeps the version 1 file as `dashboards.json.bak` and then writes version 2 (each by temp file and rename). A file with a newer schema version than 2 is not read and never written: the page shows `fileProblem`, and changes stay in memory.
- **Older builds:** a build from before SA2 (the TS service, and Rust builds before this change) does not know version 2. It reads such a file as having no tabs, starts from the starter tab, and **writes over the file at its next change**. It cannot be made to refuse it after the fact; going back to an older build, export first, or put `dashboards.json.bak` back.
- **Push** (with `dashboard`): `board: { id, name, ship: ShipRef | null, generic: boolean }` (on screen), `dashboards: BoardInfo[]` (`{ id, name, ship?, shipName?, theme?, generic, tabs: number }` in order; `shipName` is the ship's derived name), `switchOnShipChange`, `pinned` (picked by hand since the last ship change), `firstRun` (no dashboards file yet: the dashboards are the layout that ships, which the page sets once to the cell size its window shows whole, 72 px where 24 columns fit, else 48 px), `generic: { id, theme?, tabs: Tab[] }` only while a ship's dashboard is on screen, `fileProblem?: string`, `limits.dashboards: 40`.
- **Theme:** a new ship dashboard starts in its manufacturer's built-in theme where one exists (`drake` for Drake Interplanetary or a `DRAK_` class name, `rsi` for Roberts Space Industries), else the theme of the dashboard it was copied from.
- **Switching** ("Switch dashboard when I change ship", `switchOnShipChange`, off by default; in the dashboard picker until the Settings window exists): a ship key that holds for 2 s of fresh reports is recognised. Only a different ship from the last one recognised counts; leaving a ship, stale data and getting back into the same ship change nothing. With the setting on, a new ship shows its dashboard (the first by exact class name, else by manufacturer and model, case not counting), else the generic one; while a sequence runs, the switch waits until it ends. With it off, the picker offers the ship's dashboard. A dashboard picked by hand stays until the next different ship.
- **Detached windows follow:** when the dashboard changes, a single-tab window (`?tab=`, kiosk or not, and the app's native windows) shows the tab of the same name on the new dashboard, else keeps the generic dashboard's tab of that name, else its own. Restore opens the placed tabs of the dashboard on screen and the generic ones whose name it lacks.

| `type` | Fields | `result` |
|---|---|---|
| `dash.list` | | `{ dashboards: BoardInfo[], active, switchOnShipChange, pinned, firstRun }` |
| `dash.select` | `dashboard` (id) | `{ problems }`. Shows it, picked by hand |
| `dash.createForShip` | `ship?: ShipRef`, `from?` (id, default `generic`, or `default-layout` for the layout that ships), `name?`, `cell?` (with `default-layout` only: the new dashboard's cell size) | `{ problems, dashboard?: BoardInfo }`. Without `ship`, the ship the player is in (`Not in a ship: get in one, or name the ship`). A copy of `from` with its tab names, layouts, displays and bezel mappings, each tab with an id of its own (`<dashboard>-<tab>`); named for the ship's derived name (`Drake Corsair`); id from the class name (`drak_corsair`); shown at once |
| `dash.duplicate` | `dashboard`, `name?` | `{ problems, dashboard? }`. A copy for the same ship, named `<name> copy`, right after it; shown |
| `dash.rename` | `dashboard`, `name` | `{ problems, dashboard? }` |
| `dash.remove` | `dashboard` | `{ problems }`. Not the generic one (`The generic dashboard cannot be removed`); the generic one is shown if it was on screen |
| `dash.setSwitch` | `on: boolean` | `{ problems }` |
| `support.reset` | `className?` | `{ problems: [], removed: number }`. Forgets what was learned for one ship class, or every ship |

A refusal also sends a `notice`, as for the other `dash.*` messages.

**Text fields (page).** Every field and list takes its colours from five theme tokens, `input-bg`, `input-fg`, `input-border`, `input-placeholder` and `input-focus` (a theme saved before them takes them from its own `bg`, `fg`, `line`, `dim` and `accent`), with `color-scheme` set from the field colour. The built-ins are checked by a test: field text 4.5:1 on the field, the hint and the focus ring 3:1 (WCAG 2). The theme editor warns of a pair under these, and of text on the page, panels, title bar and selected under 4.5:1, without refusing the save. In a one-line field Enter accepts what it belongs to (the dialog's main button, Save, OK), Escape puts back the value it had, and Enter while an input method composes does nothing; a textarea keeps Enter for a new line. A live push never redraws a panel while a field or list in it has the focus or a pointer is down in it; it catches up afterwards.

#### Cargo and Map tabs (draft; Rust service only)

The fixed tabs `@cargo` and `@map`, after `@fleet` (cargo build plan 3.3 to 3.9). The ledger is the contract inputs' (fed by telemetry and the game log, `contract.*` above); the grid plans, the route and the places learned from telemetry are the cargo store's. Both are kept on the PC running Hardpoint, beside `fleet-layout.json`: `cargo.json` (the ledger, one plan per ship class, the dropdown's pick, ROUTE, event mode, dismissed share hints) and `cargo-places.json` (places telemetry reported that the list lacks: id, name and parent only). Kept until the player clears an entry; no history. The tab setting is `app-settings.json` `"cargo": { "tab", "firstRunSeen" }` (on by default). Nothing here sends a game action.

**Push `cargo`**, after `dash.get` and on every change: `{ enabled, firstRun, sources: { log, capture }, available: { capture }, me, ship, plan, entries, routed, eventMode, route, here, heading, crew, ask, fileProblem }`.
- `ship`: `{ className, name, scu, maxBox, auto, telemetry, exact }` or null (no ship from telemetry and none picked).
- `plan`: the sc-cargo `CargoPlan` (`grids`, placed `boxes`, the `queue`), an empty one until a box is recorded.
- `entries[]`: `{ id, letter, mine, owner, ownerName, onCrew, title, plainTitle, titleFrom, titleTo, giver, manual, state, doneBy, objectiveTexts, objectivesCompleted, objectivesTotal, largestBox, endsAt, items, steps, atFirstDrop, shareDismissed }`; `state` is `open`, `looksComplete`, `done`, `untracked` or `expired`. Each item: `{ id, commodity, total, done, pickedUp, delivered, recorded, check, aboard, pickup, destination, destinationSystem, checks }`, with each place `{ text, place, name, desc, source, was, gameSays }` and `source` one of `title`, `game`, `page`, `confirmed`, `corrected`, `typed`.
- `route`: `{ steps: [{ n, kind: 'pickup' | 'drop' | 'gateway', place, name, desc, group, system, systemName, to, toName, toSystem, letters, items, scu, free, here, current }], warnings: [{ kind, text }] }`. `here` is a pickup where the player is; `current` is a stop that counts as here (the place or its container, never a body).
- `here`: `{ place, name, desc, group, system, path, heading }` from telemetry's location, or null; `heading` is the quantum destination.
- `crew`: the crew picker's view (section 4.12) with `using`, the shared ship this tab shows; the ships' plans and entries are left out.
- `ask`: a tracked contract that may be one already listed (`{ title, candidates }`); answered with `contract.answerTracked`.

| `type` | Fields | `result` |
|---|---|---|
| `cargo.get` | | the `cargo` push's body |
| `cargo.ships` | | `{ ships: [{ className, name, scu }] }` for the dropdown |
| `cargo.places` | | `{ places: [{ id, name, desc, kind, system, generic }] }`: places a contract picks up from or delivers to |
| `cargo.map` | | `data/places/systems.json`, for the star map |
| `cargo.match` | `texts` | `{ places: [{ text, place, desc }] }`: each text matched against the place list (the confirm step) |
| `cargo.setting` | `tab?`, `firstRunSeen?` | `{ problems: [] }` |
| `cargo.ship` | `className` or null | picks the ship; null (or telemetry's own) follows telemetry |
| `cargo.box.add` | `entry`, `item`, `size` | `{ box }`, queued until placed; `{ refused }` over the ship's largest box |
| `cargo.box.minus` | `entry`, `item`, `size` | the newest queued box of that size, else the newest placed: `{ removed, queued }`, or `{ refused, onTop }` |
| `cargo.box.remove` | `box` | `{ removed }`, or `{ refused, onTop }` while boxes sit on it |
| `cargo.box.place` | `box`, `grid`, `x`, `y`, `extent` | `{ cell }` under the support rule, or `{ refused }` with the reason |
| `cargo.autoplace` | | `{ placed, unplaced, stuckSizes }` |
| `cargo.place.pick` | `entry`, `item`, `field: 'pickup' \| 'destination'`, `place` | `{ problems }` |
| `cargo.place.confirm` | `entry`, `item`, `field` | keeps a suggested place as the player's |
| `cargo.place.same` | `entry`, `item` | "same as above": the card above's places |
| `cargo.bodies` | | `{ bodies: [{ id, name, desc, system }] }`: the planets and moons |
| `cargo.place.body` | `text`, `body`, and `entry`, `item`, `field` for a card | `{ place, desc }`: a place the list lacks, put on the body the player picked and remembered in `cargo-places.json`; the route groups it with that body |
| `cargo.add` | `title`, `giver?`, `largest?`, `total?`, `source: 'page' \| 'hand'`, `items: [{ commodity, scu, pickup, destination }]` | `{ entry, merged }`; a contract already listed (by title, items and amounts) takes the items |
| `cargo.done` | `entry` | marks it done; its boxes leave the grid; kept until cleared |
| `cargo.clear` | `entry` | removes it and its boxes |
| `cargo.route` | | the contract order follows the route's stops |
| `cargo.event` | `on` | event mode (the share hint) |
| `cargo.share.dismiss` | `entry` | hides its share hint |
| `cargo.loaded` | `entry`, `item`, `on?` | `{ problems, loaded }`: the player's own Loaded tap for one step (toggles without `on`); own entries only. The game never sets it |
| `cargo.share` | `entry`, `location?: boolean` | `{ problems, share? }`: Share to CIC, or Update CIC on a shared entry (the whole contract, same share id); a new share id after a removal or a stop. `location` is the tick as the press left it, remembered for every share. Refused with the reason while the board is not ready (`board.reason`), and past 8 shares |
| `cargo.unshare` | `entry` | `{ problems }`: Stop sharing (`contractUnshare`); forgets the entry's share state |
| `cargo.crew.open` | `name` | shares this ship: `{ ship }` (peer to peer, or a CIC relay that lists `crew`; section 4.12) |
| `cargo.crew.use` | `ship` or null | which shared ship the tab shows |
| `cargo.crew.add`, `cargo.crew.remove` | `ship`, `member` | the ship's owner picks the crew |
| `cargo.crew.dropOwner` | `ship`, `owner` | the ship's owner takes a member's entries off |
| `cargo.crew.leave`, `cargo.crew.close` | `ship` | |

**Share to CIC** (design 2026-12-20-contract-board-design.md; wire in section 4.13). The `cargo` push adds:

```ts
board: null | {                      // null before the fleet client is made
  availability: 'ready' | 'oldCic' | 'needsCic';
  reason: string | null;             // "This CIC can't show contracts yet" | "Needs a CIC server"
  ask: boolean;                      // the relay lists `ask`
  location: boolean;                 // the tick, starting on
  consentSeen: boolean;              // the first-press text was shown
  count: number; max: 8;             // shared now, at most
  rows: (ContractShare & { mine?: true; entry?: string })[];  // the board; this player's own rows from what was pushed, with today's marks
  asks: { id; share; from; entry; letter; title; expiresInMs }[];  // asks for this player's shares, dropped after forMs or when the share goes
  mine: Record<share, 'asked' | 'share' | 'notNow' | 'noAnswer' | 'notTaking' | 'busy'>;  // this player's own asks
};
```

Each own entry adds `board: { state: 'off' | 'shared' | 'changed' | 'removed', share: string | null }` (`changed`: the title, a step or its fields differ from what was pushed; marks do not count; `removed`: by an admin, never sent again by itself), and each item `loaded`. Marks (loaded, delivered, done, the status) go by themselves as `contractProgress` for the step ids the row has, a run of taps within 300 ms as one; after each new connection every shared row goes again as `contractShare` (as last pushed, with today's marks). Location is only the last one or two location names, the quantum destination and an arrival time worked out once per destination, while fresh and the tick is on.

On a shared ship the letters are the ship's: one sequence across all owners (the ship owner's contracts, then each member's in the order they joined), each kept by its contract; a player's own ledger letters apply only outside a shared ship. Only the entry's owner changes its places, marks it done or clears it (`{ problems: [...] }` otherwise); any crew member records and places boxes. While a shared ship is in use and the tab is on, every plan change goes to the crew (`plan`) and this player's entries too (`entries`); with the tab off nothing is sent.

#### Fleet panel (draft; Rust service only)

The fleet panel joins a fleet (a hosted CIC relay, or later a host player's app) and shows its cards. The fleet connection itself is not this protocol: it is the fleet wire protocol in `crates/fleet-proto` (one JSON object per line over TLS), written out in section 4. Summary of that side as the client uses it:

- **Invite:** `cic://<host>:<port>?key=<server identity key>&connect=<token>[&event=<id>]` (a CIC connection code) or `...&code=<join code>` (peer to peer); IPv6 in brackets; unknown query names ignored. The key is pinned; the TLS certificate is not checked, so it can be self-signed and renew freely.
- **Hosted (section 4.3):** after `welcome`, `connect { token?, event? }`: the token from the pasted code and, only if the code carries one, its event (a new general code offers the events again, never the event joined before); on a reconnect by the bound key, no token and the event last joined. `events` shows a chooser ("You are in several events open now, pick one") and the player's `fleet.choose` sends `choose`. The token is dropped from memory once the relay answers and is never written; `fleets.json` keeps the host, the server key, `hosted`, the `eventId` joined and the portal's address. The connection string's `portal` parameter (`cic://host:port?key=...&connect=...&portal=<percent-encoded URL>`) is taken when it decodes to `https://host[:port][/path]` of at most 200 characters with no credentials, query or fragment; anything else is ignored, and a string without it keeps the address known for that server. Structure changes are made in the CIC portal: the panel never sends `change`, and shows "Open in CIC" (the event's page) in its header and, for the admiral and commanders, on seated members and Unassigned entries. A server without `connect` is refused for a connection code, and a relay without `join` for a join code. A refusal's code adds its hint (`link.hint`), e.g. "Make a new connection code in the CIC portal". A fleet refused before it was ever joined is not kept (a new connection code carries its host and key again); one joined before stays listed.
- **Handshake:** `clientHello` (protocol 2, capabilities `cards`, `subscribe`, `structure`, `join`, `connect`, `tls-binding`; the player's key and a nonce), `serverHello` (the server's key, a challenge and its signature, checked against the pin), `clientProof`, `welcome`. A server whose hello does not offer `tls-binding` is refused before the client signs anything. Then `join { code?, handle }` when the server offers `join` or `structure`, answered by `joined { event, name, member?, handle, unit?, cardEveryMs? }` or `refused { reason, code? }`. `roster { you, members }` carries the player's roles.
- **TLS channel binding** (`tls-binding`, fleet-proto 0.3.0): when both hellos offer it, both proofs (the server's in `serverHello` and the client's in `clientProof`) sign the identity transcript followed by 32 bytes of TLS exporter keying material (RFC 8446 section 7.5; rustls `export_keying_material`), label `EXPORTER-cic-fleet-identity-v1`, no context, length 32. Each side exports from its own end of the TLS session and verifies with its own value, so a party that terminates TLS in the middle and relays the handshake holds two sessions with two different values, and the proofs fail. The signed bytes, in order:

  | Bytes | What |
  |---|---|
  | 24 | `fleet-proto identity v1` and a zero byte |
  | 1 | `S` for the server's proof, `C` for the client's |
  | 32 | the server's challenge nonce |
  | 32 | the client's nonce from `clientHello` |
  | 8 | the challenge timestamp, milliseconds since the Unix epoch, signed 64-bit big-endian |
  | 32 | the server's ed25519 identity key |
  | 32 | the client's ed25519 identity key |
  | 32 | the TLS binding (only when both sides offer `tls-binding`) |

  The signature is ed25519 over those bytes as they are (161 bytes unbound, 193 bound).
- **Rejoin by key:** a restarted app has no join code (it is never written down), so it sends `join` with no `code`; a server that knows the member's key takes it, and one that does not answers `refused` (or closes, which the app reports as needing the invite again).
- **Me:** `joined.member` is the id the event knows the player by (the CIC user id); the player's own card is shown under it, and is sent with the key's text form for the relay to rewrite.
- **Ship cards** (`ship:<unit id>`) are taken only over the server connection, from a relay or a peer-to-peer host.
- **Then:** the player's `card` at the server's rate (500 ms unless `joined` says otherwise, 200 ms at most), `subscribe` when the viewer's fields change, and in: `card`, `structure`, `subscribe` (the fields asked of this sender). Leaving sends `bye { reason: "leave" }`.
- **Heartbeat:** the card is the link's heartbeat, so a server never asks a rate slower than 10 s (the client caps it there). A CIC relay closes an attached connection it hears no line from for 30 s (CIC 0.3.1; 5 minutes before).
- **Reconnect:** a lost connection is tried again after 1 s, doubling to 30 s, each wait up to a fifth shorter at random; reset once connected. A refusal (wrong key, bad code, another protocol major, the server's `refused`) is not retried.
- **Files** in the settings folder: `fleet-identity.key` (the player's ed25519 seed, base64url, user-only), `fleets.json` (`{ schemaVersion: 1, fleets: { host, port, key, handle, event?, hosted?, eventId?, portal? }[], active? }`, at most 16, checked on reading; never a join code or connection token), `fleet-consent.json` (`{ schemaVersion: 1, fields: FieldId[], extra?: string[] }`; nothing until the player turns fields on; `extra` the card extras ticked, by catalog id, 0.4.2). The join code is held in memory until the first `joined` and never written (reconnects are by key, so a host that restarted answers `session_ended`, 0.4.2); the connection token only until the relay answers.

**Push,** to a page that sent `dash.get`: `{ type: 'fleet', ...FleetModel }`, when a card arrives, the connection changes or the viewer's view changes, at least every second, and at most every 200 ms.

```ts
type FleetModel = {
  me: { member: string; key: string; fingerprint: string };   // the id the event knows (else the key), the fleet key, its fingerprint
  link: Link;
  sharing: boolean;              // online with at least one field consented to
  layout: 'event' | 'personal';  // the event's groups (the server sent a structure) or the viewer's own
  admiralAllowed: boolean;       // personal: always; event: a role above member
  schema: 1;                     // the card schema the service reads
  staleMs: 10000;                // a card older than this is OFFLINE
  fields: { id: FieldId; label: string; consent: 'ship' | 'character' | 'detail' }[];
  extras: { id: string; label: string; unit?: string }[];   // 0.4.2: catalog values with "shareable": true beyond the fixed fields, for What I send
  readyDefined: number;   // 0.4.2: how many extras this player's catalog defines; the first limits.extras are asked for, the load report says so past it
  limits: { groups: 20; name: 40; members: 64 };
  view: FleetView;               // the viewer's own arrangement (below)
  members: Member[];             // in the order first received, this player's own card included
  wings: Wing[];                 // personal: the viewer's groups; event: a two-level summary of the tree
  groups: Group[];               // the same groups, flat, in the same order
  tree: EventTree | null;        // event layout: the unit tree, drawn as cards or admiral rows
  unassigned: Person[];          // the admiral and commanders: members with no seat or role (no card data)
  placed: boolean;               // event layout: false while Unassigned (the panel shows the own card only)
  commander: boolean;            // the admiral or a commander: "Open in CIC" on seated members and Unassigned entries
  eventUrl: string | null;       // hosted, with the portal known: <portal>/events/<event id>; null for older connection strings
  rollup: Rollup;                // every member card (ship cards left out)
  host: HostView | null;         // peer-to-peer hosting (below); null on a companion's page only before the first push
};
type HostView = { hosting: boolean; port: number; handle: string; fingerprint: string;   // this PC's fleet key
  lanAddress: string | null; publicAddress: string | null;   // the route-out address; the one the host typed
  code: string | null; invite: string | null; publicInvite: string | null;   // while hosting
  members: { member: string; handle: string; fingerprint: string; connected: boolean; host: boolean }[];
  bans: { key: string; fingerprint: string; handle: string; at: number }[];   // handle: draw escaped
  maxMembers: 64; problem: string | null };
type RoleTag = { role: Role; label: string; icon: string };   // Role::label, Role::icon
type Person = { member: string; handle: string; connected: boolean; card: boolean; seated: boolean };
type EventTree = { id: string; name: string; admiral: Person | null; admiralRole: RoleTag; rollup: Rollup; units: UnitNode[] };
type UnitNode = { id: string; kind: UnitKind; kindLabel: string; name: string; leadRole: RoleTag; leads: Person[];
  seats: (Person & { role: RoleTag; notAboard: boolean })[];   // by seat role, then status; notAboard is a hint only
  shipCard: string | null;       // ship:<id> once a ship card came; always null for a fighter
  fighter: boolean;              // a squadron's ship: the Pilot's own card is the ship card, the Copilot's under it
  open: boolean;                 // false: a unit above the viewer's, name and lead only
  rollup: Rollup;                // rollup_as: "5/6 Crew up", "3/4 Pilots up", "7/8 Soldiers up"; a fighter counts its seats as Pilots
  units: UnitNode[] };
type Link = {
  state: 'none' | 'connecting' | 'online' | 'offline' | 'refused';   // connecting with choices: waiting for the event choice
  fleet: FleetRef | null;        // the fleet connected to or being connected to
  server: string | null;         // the server's name
  event: { id: string; name: string; group?: string } | null;
  pending: boolean;              // always false since protocol 2 (no approval step)
  handle: string | null;         // as the event knows it (may carry a suffix)
  grants: { role: Role; scope: { kind: 'event' | 'unit'; id?: string } }[];
  problem: string | null;        // why it is offline or refused
  hint: string | null;           // refused: what to do, from the refusal code
  code: RefusalCode | null;      // refused: the server's code, when it gave one (section 4.3, 4.4)
  choices: EventChoice[] | null; // the relay's open events while it waits for fleet.choose
  retryMs: number | null;        // offline: the wait before the next try
  attempt: number;
  fleets: FleetRef[];            // joined before, most recent first
  consent: FieldId[];            // what this player sends
  consentExtra: string[];        // 0.4.2: the card extras this player sends, by catalog id
  carriesExtras: boolean;        // 0.4.2: a peer-to-peer host that relays extras, every member connected reading them; false on a CIC relay. What I send says "This fleet can't show it yet" beside a ticked extra while online and false
  askedExtra: string[];          // 0.4.2: the extras someone in this player's audience asked for (their catalog defines them); beside a ticked one not here, What I send says "Nobody here has this one yet"
};
type FleetRef = { address: string; key: string; fingerprint: string; handle: string; event?: string; hosted: boolean;
  portal?: string };             // hosted: the CIC portal's https address, from the connection string
type Role = 'admiral' | 'fleet_commander' | 'wing_commander' | 'ground_commander' | 'squadron_commander'
  | 'squad_commander' | 'captain' | 'pilot' | 'copilot' | 'crew' | 'soldier';   // section 4.5
type Wing = { id: string | null; name: string; commanders: string[]; groups: Group[]; rollup: Rollup };   // id null: the groups in no wing
type Group = { id: string | null; name: string; collapsed: boolean; members: string[]; leaders: string[]; rollup: Rollup };
type Member = Card & { status: Status; ageMs: number; group: string | null; roles: Role[]; me: boolean;  // roles: lead roles only, highest first
  ship: boolean; sourceLabel?: string; extraDropped?: number; values?: { [id: string]: ValueEntry } };   // extraDropped (0.4.2): extras on the card over the caps, left out; values (0.4.2): the card's extras this player's catalog defines, and its single-value fields (ship name, class, mode, shields, hull, both fuels, role, seat, health, oxygen, speed, altitude) by the catalog value each is built from, drawn through this catalog as the values push draws a value (empty once stale), what a widget that reads this member shows; a ship card: "via Rook (Pilot)", "no report for 4 s", "OFFLINE", ...; greyed when OFFLINE
type Card = { schema: 1; member: string; handle: string; sharing: { ship: boolean; character: boolean; detail: boolean; location?: boolean };
  state?: 'UP' | 'DOWNED' | 'DEAD' | 'RESPAWNED';                  // only with character sharing
  fields: Partial<Record<FieldId, { text: string; tone: Tone; fraction?: number; items?: Reading[] }>>;
  extra?: { id: string; value: number | boolean | string }[] };   // 0.7.0: values outside FieldId, drawn through the viewer's own catalog entry
type Status = 'UP' | 'DOWNED' | 'DEAD' | 'RESPAWNED' | 'OFFLINE' | 'UNKNOWN';   // OFFLINE: stale; UNKNOWN: no character sharing
type Rollup = { total; up; downed; dead; offline; unknown: number; text: string };     // text: "4/6 up, 1 downed, 1 dead"; up counts RESPAWNED
type FieldId = 'ship.name' | 'ship.class' | 'ship.mode' | 'ship.shields' | 'ship.hull' | 'ship.fuel' | 'ship.quantum'
  | 'ship.cautions' | 'ship.weapons' | 'ship.aboard' | 'ship.crew_role' | 'ship.seat' | 'char.health' | 'char.oxygen' | 'char.activity'
  | 'detail.shield_faces' | 'detail.power' | 'detail.speed' | 'detail.altitude' | 'location.place';
```

- **Layout:** with an event structure the panel draws `tree`: event, then fleets, wings and ground forces, then ships, squadrons and squads, then a squadron's ships; each unit with its lead (role icon and label), its seats (cards, or "not connected yet" rows), a ship card where one came (a fleet's ships only: a squadron's ship is drawn as its Pilot's own card, with the Copilot's under it), and a labelled roll-up; then the Unassigned bucket for those who see it. `wings` is the event's top units (fleet, wing, ground) in order, each with its child units as groups (a fleet's ships, a wing's squadrons with all their ships' seats, a ground force's squads), then, when any card's member has no seat, a section with `id: null` holding an "Unassigned" group. Without one, `wings` is one section with `id: null` holding the viewer's groups and Ungrouped. The admiral view is the same structure condensed: one row per member, roll-ups per group and per wing.
- **Consent, per field:** the player chooses field by field what their card carries; nothing until they opt in. It is applied in the service before anything leaves: the card is built from consented fields only and filtered again against the consent and the subscription just before it is written. A card with no fields still carries the handle and key (presence). A card's `sharing` says which groups it carries any field of; `state` goes only with character sharing. The aUEC balance, keybinds and sequences are never on a card.
- **Subscription:** the sender sends the fields the server asks of it (`subscribe`), else every card field it consents to; the viewer asks for `view.fields`, plus the `detail.*` fields while a page has a detail view open (`fleet.detail`).
- **Group order:** within a group, members are sorted DOWNED, DEAD, RESPAWNED, UP, UNKNOWN, OFFLINE, keeping the given order within each. Members in a group but not received are not listed.
- **States:** from the game's events (`ACTOR_SPAWN` up, `ACTOR_DOWNED` downed unless dead, `ACTOR_DEAD`, `ACTOR_RESPAWN` respawned for 30 s, then up) and the health gauge (zero is downed; a downed member back at 50% or more is up, since the game sends no revive event; not checked in game).
- **Fields:** `ship.cautions` is the lit cautions' short names (`HIT MISL`), or `NONE`; `ship.weapons` is ready/total; `ship.aboard` is `IN SHIP` or `NOT IN SHIP`; `char.activity` is `SEATED, PILOT`, `ON FOOT` or `EVA`; `detail.shield_faces` and `detail.power` carry `items`. A field the sender shares but the game does not report is a dash.

**Page messages** (answered with `result`; a refusal also sends a `notice`):

| `type` | Fields | `result` |
|---|---|---|
| `fleet.join` | `invite`, `handle` | `{ problems }`. Checks the invite and, for a join code, the handle (1 to 40 characters, no `<`, `>` or control characters) at once; a connection code takes the account's handle. The connection then shows in `link` |
| `fleet.choose` | `event` | `{ problems }`. One of `link.choices` |
| `fleet.connect` | `key` (a joined fleet's server key) | `{ problems }`. Connects again (another fleet's connection closes first) |
| `fleet.leave` | `key` | `{ problems }`. Tells the server when connected to it, and forgets the fleet here |
| `fleet.consent` | `fields: (FieldId \| string)[]` | `{ problems }`. What this player sends: fixed fields, and (0.4.2) ids from `extras`; any other id is refused. `[]` sends nothing but presence |
| `fleet.preview` | | `{ card }`: this player's card now, exactly as it would leave for a viewer who asks for every field |
| `fleet.ask` | `share` | `{ problems }`: "Ask to share" on a board row (section 4.13 `ask`); refused when the relay does not list `ask`, the row is gone or done, or within 10 minutes of a Not now. Asking again while one is open sends nothing |
| `fleet.askReply` | `ask` (the ask's id), `answer: 'share' \| 'notNow' \| 'mute'` | `{ problems }`: the owner's answer (`askReply`); the ask line goes. Named `ask`, not `id`, since `id` is the message's own |
| `fleet.group.add` | `name` | `{ problems, group? }`: a new group of the viewer's own, id `group-<n>`, at the end |
| `fleet.group.rename` | `group` (id), `name` | `{ problems }` |
| `fleet.group.move` | `group`, `to` (index) | `{ problems }` |
| `fleet.group.collapse` | `group`, `collapsed: boolean` | `{ problems }` |
| `fleet.group.remove` | `group` | `{ problems }`. Its members go back to Ungrouped |
| `fleet.assign` | `member`, `group: string \| null`, `index?` | `{ problems }`. Into a group (at `index`, else last), out of any other; `null` is Ungrouped |
| `fleet.fields` | `fields: FieldId[]` | `{ problems }`. The card fields to show and subscribe to; `detail.*` cannot be chosen |
| `fleet.admiral` | `on: boolean` | `{ problems }` |
| `fleet.layout.get` | `key`: `p2p` or `event:<event id>` | `{ key, layout: Layout \| null }`: the Fleet tab's saved layout for that event, or for peer-to-peer sessions |
| `fleet.layout.save` | `key`, `layout: Layout \| null` | `{ problems }`. Saves the Fleet tab layout (`null` clears it, back to the starter). Every open dashboard page then gets the push `{ type: "fleetLayout" }` and asks again. Allowed from a companion |
| `fleet.detail` | `member: string \| null` | `null`. Opens (or closes) this page's detail view, which subscribes to the detail fields |
| `fleet.inspect` | `invite` | `{ problems, invite? }`: `{ address, fingerprint, key, hosted, hostName }` before joining, so the join screen names the host (`hostName` is the invite's `name` label; the key is what Hardpoint checks) |
| `fleet.host.start` | `handle`, `port?` (1024 to 65535; the saved one, else 47522) | `{ problems }`. Starts hosting on every interface and joins it from this Hardpoint over loopback (another fleet's connection closes first) |
| `fleet.host.stop` | | `{ problems }`. Leaves and ends the session: members are told and dropped |
| `fleet.host.address` | `address` (host or DNS name, optional `:port`; empty clears) | `{ problems }`. The public invite's address |
| `fleet.host.rotate` | | `{ problems }`. New code: the old one is refused at once, members stay |
| `fleet.host.kick` | `member` | `{ problems }`. A bad player: dropped, key banned, code replaced |
| `fleet.host.remove` | `member` | `{ problems }`. A bad connection: dropped; joins again with the current code |
| `fleet.host.lift` | `key` | `{ problems }`. Lifts a ban |

The viewer's own groups (`fleet.group.*`, `fleet.assign`) apply to the personal layout; an event's groups are the server's. A peer-to-peer host sends no structure, so in mode B every player, the host included, groups the cards in their own panel; nothing about it is sent. With no structure, a card whose member the roster no longer lists (removed or kicked) is dropped at once.

**Hosting** (peer to peer, mode B, section 4.4; Rust service only): the fleet panel's Host button opens the Hosting section, a local page's only (a companion's page is refused: "Hosting is set on the game PC itself"). Settings in `app-settings.json` under `fleet.host`: `{ port?, handle?, publicAddress? }`. Files: `fleet-bans.json` in the settings folder (`{ schemaVersion: 1, bans: { key, handle, at }[] }`, user-only, at most 500, checked on reading). The invite is `cic://<LAN address>:<port>?key=<fleet key>&code=<code>&name=<host handle, percent-encoded>`, and the same with the public address. Players outside the LAN need TCP `port` forwarded to the host PC by hand (no UPnP in this release) or a VPN; Windows asks to allow Hardpoint on private networks the first time. A restart of the host's Hardpoint ends the session (members get `session_ended` and need a new invite); bans stay. Logs carry counts only.

**The viewer's view** (`fleet-view.json` in the settings folder; plain text, never sent to anyone):

```ts
type FleetView = { schemaVersion: 1; groups: { id: string; name: string; collapsed: boolean; members: string[] }[]; fields: FieldId[]; admiral: boolean };
```

- At most 20 groups and 64 members per group; a member (by fleet identity, 1 to 64 of `A-Z a-z 0-9 _ -`) is in one group at most; group ids are 1 to 40 of `a-z 0-9 _ -`; names are 1 to 40 characters of plain text (no `<`, `>` or control characters).
- On reading the file, anything wrong (an unknown field, a bad or repeated group, a member already in a group, an unknown card field) is left out and logged. A file over 256 KiB is not read.

## 3. MFD (current)

This protocol is replaced by the screens and will not be ported as is. It is documented here so the replacement keeps what the MIP needs.

- The page is `GET /mfd?screen=left|center|right`; the WebSocket is at `/mip`, with the same Origin rule.
- Hello: `{ type: 'hello', token, screen }`.

**Page to service:**
- `{ type: 'key', pos }`
- `{ type: 'page', page }`
- `{ type: 'bezel.save', mapping }`
- `{ type: 'bezel.clear' }`
- `{ type: 'startPage', page }`
- `{ type: 'reset' }`

**Service to page:**
- `{ type: 'model', model }`
- `{ type: 'settings', screen, settings, pages, keys }`
- `{ type: 'error', message }`

## 4. Fleet wire protocol (fleet-proto 0.6.0)

**Source of truth:** `crates/fleet-proto` (tag `fleet-proto/v0.5.0`; a CIC relay from cic-panel 0.2 implements 0.5.0 with `crew`, an older relay is on `fleet-proto/v0.4.2`). The CIC relay and Hardpoint both implement this. One JSON object per line over TLS, at most 64 KiB a line, UTF-8; field names camelCase unless shown otherwise; an absent optional field is left out, not `null` (except where `null` is shown). A side ignores fields and capabilities it does not know.

**Protocol 2.0.** 0.4.0 replaces wings, groups and keys with a unit tree and member ids, which an older side would misread, so the major is 2: a 1.x side and a 2.x side refuse each other in the handshake ("this side needs protocol 2.x"). The identity handshake and the TLS channel binding are unchanged from 0.3.0 (section 2a, Fleet panel, for the signed bytes).

### 4.1 Two modes, one client

| | Hosted (CIC relay) | Peer to peer (mode B, a host player's app) |
|---|---|---|
| Invite | `cic://<host>:<port>?key=<server key>&connect=<token>[&event=<event id>]` | `cic://<host>:<port>?key=<server key>&code=<join code>` |
| Server offers | `connect` | `join` |
| After `welcome` | `connect` | `join` (as in 0.2.0 and 0.3.0) |
| Member id | the CIC account's user id | the member's key, text form |
| Who builds the structure | the CIC portal (admin, admiral) | the host's app; the host is the admiral |

Hosted mode uses the unit tree, roles, visibility rules and ship cards below. Mode B is an impromptu group of friends who joined the host: no roles, units or seats on the wire, and every member (the host included) receives every member's card, each sender's consent still applied. The host keeps a flat tree in memory only, for the visibility rules (`EventStructure::p2p_default` and `p2p_seat`: wing `Wing`, squadron `Squadron`, each joiner, the host included, Pilot of their own ship), and sends no `structure`; `roster` carries handles and keys with no roles or units, and `you` is empty. With a flat tree a host builds no ship cards. Grouping is each viewer's own, made and kept in their own app and never sent. The host's only powers are moderation: Kick, Remove and a new code.

**The host must hold a seat** in that tree as well as the admiral role (0.4.2). The admiral grant is the event's, not a unit's, so an admiral with no seat and no lead has no home unit, and `can_see_card` gives nobody else their card. `p2p_default` seats the host as Pilot of their own ship, so no caller can forget it.

### 4.2 Handshake and capabilities

`clientHello`, `serverHello`, `clientProof`, `welcome` as in 0.3.0. Capabilities: `cards`, `subscribe`, `structure`, `join`, `connect` (new), `tls-binding`, `crew` (0.5.0, protocol 2.1; section 4.12), `contracts` and `ask` (0.6.0, protocol 2.2; section 4.13). Hardpoint offers both `join` and `connect`; a relay offers `connect`, a host app `join`. Hardpoint refuses a server without `tls-binding`. Hardpoint offers `crew` to every server and uses it only when the welcome lists it.

```ts
{ type: 'welcome', event: '', capabilities: string[] }   // event stays empty until joined
```

### 4.3 Connect (hosted)

**Invite.** `connect` is a connection token: 32 random bytes, base64url without padding, exactly 43 characters (the last character's 2 spare bits zero). It is pasted, never typed. `event` (an event id, 1 to 40 of `a-z 0-9 _ -`) is present on a per-event invite. An invite carries exactly one of `code` and `connect`; `event` only with `connect`. Hardpoint keeps the host, port and server key, never the token.

**Tokens, on the relay.**
- Made with `fleet_proto::invite::new_connect_token`, stored as `connect_token_digest` (SHA-256).
- Spent on the first successful `connect`. The binding it makes (this key to this account) lasts until 12 hours after the token was issued.
- A general token is the profile's "Connect Hardpoint"; a per-event token is "Connect Hardpoint to this event" on the user's event page, for that user and that event only. Same binding rules.
- A new token for an account drops its current binding and live connection at once. Kick, revoke and password reset drop the binding too.

**Messages.**

```ts
// client, after welcome
{ type: 'connect', token?: string, event?: string }
// server: the user's open events, when it cannot pick one
{ type: 'events', events: { id: string; name: string; unit?: string; role?: Role }[] }
// client: the event picked
{ type: 'choose', event: string }
// server: attached (also the answer to join)
{ type: 'joined', event: string, name: string, member?: string, handle: string, unit?: string,
  grants?: Grant[], cardEveryMs?: number }
```

**Flow.**
1. With a token: the relay checks it (unknown, spent, expired: `refused` with that code), binds the key, spends the token, and closes any other live connection of the account.
2. Without a token: the key must already be bound (else `unbound`), within its 12 hours (else `token_expired`), to an account that is not revoked (else `revoked`).
3. The event:
   - a per-event token joins its event at once (`event` absent or equal, else `wrong_event`);
   - otherwise `event`, when sent and the user is in it and it is open, joins that event (a reconnect sends the event it was in);
   - otherwise, with exactly one open event, that one;
   - otherwise `events` with the open events (possibly none). The relay sends `events` again whenever the list changes, until the client sends `choose`. `choose` of an event not in the list is refused with `no_such_event`.
4. `joined`, then `roster` and `structure`, then cards. `member` is the user id, so Hardpoint finds its own card and roster entry; `unit` is absent while Unassigned.

**Refusals.**

```ts
{ type: 'refused', reason: string, code?: RefusalCode }
type RefusalCode = 'token_spent' | 'token_expired' | 'token_unknown' | 'unbound' | 'kicked' | 'revoked'
  | 'no_such_event' | 'wrong_event'
  | 'banned' | 'bad_code' | 'full' | 'session_ended';   // 0.4.2; a code the app does not know reads as other
```

| Code | When | Hardpoint says |
|---|---|---|
| `token_spent` | the token was used already | the reason, then "Make a new connection code in the CIC portal" |
| `token_expired` | the token or the binding is past its 12 hours | the same |
| `token_unknown` | no account has the token | the same |
| `unbound` | a tokenless `connect` from a key with no binding | the same |
| `kicked` | kicked from the event (or from every event a general token offers) | the reason |
| `revoked` | the account is disabled | the reason, then "The account is disabled: ask a CIC admin" |
| `no_such_event` | `choose` named an event not offered | the reason |
| `wrong_event` | a per-event token sent with another event | the reason |

A kick or revoke while connected is `refused { code: 'kicked' | 'revoked' }` and the close. A refusal is not retried.

### 4.4 Join (peer to peer)

```ts
{ type: 'join', code?: string, handle: string }   // no code: rejoin by key
```

Answered by `joined` (with `member` the key's text form) or `refused`, as in 0.3.0. The `joined` fields `group` and `pending` are gone (no approval step); an older server's `group` is ignored.

**The code** (0.4.2): 16 characters of `A-Z a-z 0-9` (about 95 bits) from the system's CSPRNG, as the identity key, written in groups of four joined by `-` (`fleet_proto::invite::new_join_code`, e.g. `Q7mK-2xPa-Lr9T-c4Wd`). The host holds it in memory only. A new code replaces the old one at once: the old one is refused, members already joined stay.

**The host decides, in order:**
1. a banned key: `refused { code: 'banned' }`, whatever the code;
2. a key in this session (joined before, not kicked or removed): joined, with or without a code (rejoin by key, also after the code changed);

**Kick and Remove** (the host's): Kick is for a bad player: the connection is closed with `refused { code: 'banned' }`, the key is banned (the ban outlives the session and a host restart, until the host lifts it) and the code is replaced at once, so the invite the player had is dead; the members still connected stay. Remove is for a bad connection: the connection is closed with `refused { code: 'kicked' }` and the key is forgotten, so the member joins again with the current code.
3. a new key with the current code: joined, placed as Pilot of a new ship (`p2p_seat`), unless the event has its most members (`full`);
4. a new key with no code: `session_ended` (the host's session ended, such as a host restart, so a rejoin by key has nothing to rejoin);
5. otherwise `bad_code`. Ten wrong codes from one address in ten minutes refuse that address (`bad_code`) until the oldest leaves the window.

A handle another member of the session holds (ignoring case) gets `-2`, `-3`, ... (shortened to fit 40 characters); `joined.handle` says the one given.

| Code | When | Hardpoint says |
|---|---|---|
| `banned` | the host kicked (and so banned) this key, now or before | the reason, then "The host banned this fleet key: only the host can lift it" |
| `bad_code` | a wrong or old code, or too many wrong codes from the address | the reason, then "Ask the host for the current invite" |
| `full` | the event has its most members (64) | the reason, then "The fleet is full: ask the host to make room" |
| `session_ended` | a rejoin by key the session does not know | the reason, then "The host's session ended: ask the host for a new invite once they host again" |
| `kicked` | the host removed the member (peer to peer), or kicked them from the event (hosted) | the reason |

**Exposure limits** of a host's listener (0.4.2), which takes connections from the internet through a port forward: the TLS handshake and the identity handshake within 10 s, `join` within 30 s of the connection; at most 32 connections not yet joined at once; the failed-code limit above; 64 KiB lines; at most 64 members, the host's own included. The host's own app joins over loopback with the host's key: counted as a member, never held by the failed-code limit. TLS 1.3, the pinned host key, the code and these limits are the whole defence; no address filter, since joiners may be anywhere.

### 4.5 The unit tree

```text
event (admiral)
├── fleet (fleet_commander)
│   └── ship (captain; pilot, copilot, crew)
├── wing (wing_commander)
│   └── squadron (squadron_commander)
│       └── ship (pilot, copilot): one per pilot
└── ground (ground_commander)
    └── squad (squad_commander; soldier)
```

```ts
type EventStructure = {
  event: { id: string; name: string; state: 'draft' | 'open' | 'closed' };
  admiral?: string;                 // member id
  units: Unit[];
  unassigned?: string[];            // in the event with no seat and no role
};
type Unit = {
  id: string;                       // 1 to 40 of a-z 0-9 _ -
  kind: 'fleet' | 'wing' | 'ground' | 'squadron' | 'ship' | 'squad';
  name: string;                     // 1 to 40 characters, no < > or control characters
  parent?: string;                  // absent: directly under the event
  lead?: string[];                  // member ids holding the kind's lead role
  seats?: { member: string; role: 'pilot' | 'copilot' | 'crew' | 'soldier' }[];
};
type Role = 'admiral' | 'fleet_commander' | 'wing_commander' | 'ground_commander' | 'squadron_commander'
  | 'squad_commander' | 'captain' | 'pilot' | 'copilot' | 'crew' | 'soldier';
type Grant = { role: Role; scope: { kind: 'event' } | { kind: 'unit'; id: string } };
```

**Rules** (`EventStructure::problems`):
- Parents: fleet, wing and ground sit under the event; a squadron in a wing; a ship in a fleet or a squadron; a squad in ground.
- Lead role by kind: fleet `fleet_commander`, wing `wing_commander`, ground `ground_commander`, squadron `squadron_commander`, ship `captain` (at most one, fleet ships only), squad `squad_commander`.
- Seats: a fleet's ship takes `pilot`, `copilot` and `crew`; a squadron's ship `pilot` and `copilot`; a squad `soldier`. At most one pilot and one copilot per ship. Every craft is a ship; its pilot is the ship card's source.
- A member sits in at most one seat in the whole event, so roll-ups count everyone once. A captain sits in their ship too (as pilot, copilot or crew); a squadron commander flies one of the squadron's ships; a squad commander is one of its soldiers.
- Unassigned members hold no seat and no role. At most 200 units.

**Roles, labels and icons** (`Role::label`, `Role::icon`; the icon id is the wire name with `-` for `_`):

| Role | Label | Icon id | Kind |
|---|---|---|---|
| `admiral` | Admiral | `admiral` | lead, the event |
| `fleet_commander` | Fleet Commander | `fleet-commander` | lead, fleet |
| `wing_commander` | Wing Commander | `wing-commander` | lead, wing |
| `ground_commander` | Ground Commander | `ground-commander` | lead, ground |
| `squadron_commander` | Squadron Commander | `squadron-commander` | lead, squadron |
| `squad_commander` | Squad Commander | `squad-commander` | lead, squad |
| `captain` | Captain | `captain` | lead, ship in a fleet |
| `pilot` | Pilot | `pilot` | seat, any ship |
| `copilot` | Copilot | `copilot` | seat, any ship |
| `crew` | Crew | `crew` | seat, ship in a fleet |
| `soldier` | Soldier | `soldier` | seat, squad |

### 4.6 Who sees what

All of it is worked out from the structure on every change, never cached per connection (`EventStructure` methods).

- **Units seen** (`visible_units`): the member's own seat's unit; for a seat on a squadron's ship, the whole squadron (pilots and copilots see their squadron); and everything under any unit they lead; the admiral sees every unit. A captain sees their own ship and crew, not the fleet's other ships.
- **Cards** (`can_see_card`, `card_audience`): a viewer receives a member's card when it is their own, or when the viewer sees the member's seat unit or a unit the member leads. An Unassigned member's card goes to nobody but themselves: connecting while Unassigned gives a member view with their own card only, until they are placed.
- **Unassigned bucket** (`sees_unassigned`): the admiral and the commanders (fleet, wing, ground, squadron and squad commanders, not captains) see Unassigned members as roster entries, never their cards.
- **Roster** (`roster_for`): the viewer, the admiral, everyone leading or seated in a unit the viewer sees, the leads of the units above the viewer's own, and the Unassigned when the viewer sees that bucket.
- **Structure sent** (`view_for`): the units the viewer sees, with their seats; the units above them with name and lead only; `unassigned` only for those who see the bucket. The admiral receives all of it.
- **Ship card audience** (`ship_card_audience`): those who see the ship, intersected with the source's own card audience, so a ship card never reaches anyone who could not see its source's card.

### 4.7 Roster

```ts
{ type: 'roster', you: Grant[], members: RosterEntry[] }
type RosterEntry = {
  member: string;     // user id (hosted) or key (peer to peer); cards carry the same id
  handle?: string;
  role?: Role;        // highest role; absent while Unassigned
  unit?: string;      // the seat's unit, else the unit led; absent while Unassigned (or the admiral with no seat)
  key?: string;       // the fleet key, only while connected: no key is "not connected yet"
  crew?: CrewKey;     // 0.5.0: the member's signed crew key, only while connected with `crew` (4.12)
};
```

Sent after `joined` and with every structure push. `icon` and `fingerprint` from 0.3.0 are gone: the icon comes from the role, the fingerprint from the key.

### 4.8 Structure changes

```ts
{ type: 'structure', structure: EventStructure }   // server, as view_for this member
{ type: 'change', change: StructureChange }        // client
{ type: 'changeRefused', reason: string }          // server; the connection stays
type StructureChange =
  | { op: 'setAdmiral'; member: string | null }                 // portal only, never over the wire
  | { op: 'addUnit'; id: string; kind: UnitKind; name: string; parent: string | null }
  | { op: 'renameUnit'; id: string; name: string }
  | { op: 'moveUnit'; id: string; parent: string | null }
  | { op: 'removeUnit'; id: string }                             // with its subtree; members become Unassigned
  | { op: 'setLead'; unit: string; member: string; on: boolean }
  | { op: 'place'; member: string; unit: string | null; role: Role | null };  // into a seat, out of any other; unit null: Unassigned
```

- `EventStructure::apply` applies a change and keeps the rules, or refuses it and changes nothing. `place` with no role takes the unit's first free seat (Pilot, then Copilot, then Crew; Soldier in a squad).
- Who may (`may_change`): the admiral, every change but `setAdmiral`; a commander, `place` and `setLead` within the units under theirs (not their own unit's lead), taking an Unassigned member or one already under them. Server admins change anything in the portal.
- Hardpoint never sends `change`: its panel links to the CIC portal instead (section 2a).
- After any change, from the portal or a member, the server sends every affected member a new `structure` and `roster`, so a member placed out of Unassigned sees their unit at once.

### 4.9 Cards

The card is as in 0.3.0 (schema 1) with these changes:
- `member` is the member id. Hardpoint sends its key's text form; the relay checks it against the connection's key and rewrites it to the user id (as it rewrites `handle`) before relaying.
- New fields in the Ship consent group: `ship.class` (the vehicle's class name, "Ship class"), `ship.crew_role` (the actor's crew role: `PILOT`, `GUNNER`, `CREW`, "Crew role") and `ship.seat` (the seat name, "Seat"). Like every field, nothing is sent until the player consents.
- `source` appears only on ship cards (below); a member's card with one is refused.
- 0.5.0: `location.place` ("Location") in its own consent group, `location`, off unless the player turns it on. Its text is the deepest place the game names, and its `items` are the place path, system first (`label` the place id, `text` the shown name). No coordinates: the game sends none. `sharing.location` is written only when true, so a card without it is as in 0.4; a 0.4 viewer drops the field. The crime stat is never on a card.
- 0.7.0: `extra`, a list of `{ id, value }` for values outside the fixed fields, by catalog id (`actor.heart_rate`), never a fixed field's id. `value` is the value as the sender's telemetry has it: a number, `true` or `false`, or plain text; a percentage travels as its 0..1 fraction. No name or unit travels: a viewer takes an extra only when its own catalog defines a value with the same id, and draws it through that definition (its name, unit, decimals, scale and look); one whose kind does not match the viewer's definition shows no data. A viewer says it is ready for an extra by asking for it: `subscribe` lists, in `extra`, the extra ids its catalog defines, whatever their `"shareable"` says (shareable is about sending, never receiving), and a sender sends an extra only when its catalog marks the value `"shareable": true`, the player ticked it in What I send, and a viewer asked for it; a host passes each viewer only what it asked for. `SendConsent` carries the ticked extras in its own `extra` list. Capped on writing and on reading, at the sender, a host and a viewer: at most 96 extras on a card (with the fixed-field caps below, any card fits one 64 KiB frame: a card far over every cap is tested to come out of the writer within one frame and read back), an id 1 to 64 of `a-z 0-9 _ . -`, a number finite, a text up to 80 characters. Text loses control characters and direction marks (U+202A to U+202E, U+2066 to U+2069) before the cap is checked. An extra over a cap is dropped; past 96 the first ones are kept and the rest dropped; the viewer notes what was dropped, and the card itself is kept. A `subscribe` asks for at most 384 extras (`MAX_ASKED`: a host asks a sender for what all its viewers asked for together, and logs how many it left out past that). A player ticks at most 96 in What I send, and asks for at most 96: the load report says when their catalog defines more. Left out when empty, so a card without extras is as in 0.6. A reader before 0.7.0 ignores the key (tested against the public 0.4.2 decoder), and so does a CIC relay, which carries only the fixed fields. Also from 0.7.0, a fixed field's text and a row's text are clipped to 72 characters and a row's label to 64, ending in "…", on writing and on reading, never refused, and lose control characters and direction marks; a field keeps at most 8 shield faces and 12 power rows (the first ones) and 8 location levels (the most exact, the last ones). The caps sit over the longest real values in the repo's data (an addressed place name 59, a place id 57, a ship name 40, the caution list 44), so no text the app shows today is cut. A reader before 0.7.0 takes a clipped card as any other (tested against the public 0.4.2 decoder and the CIC relay at its pin). The `extras` capability says a server relays them; a peer-to-peer host marks `extras: true` on the roster entries of members whose Hardpoint reads them. A ship card carries none.

### 4.10 Ship cards

The relay builds one card per ship (`fleet_proto::ship_card`) from the cards it already receives, so there is no extra traffic.

```ts
type ShipCard = Card & {
  member: `ship:${string}`;          // ship:<unit id>, outside the member space
  handle: string;                     // the ship's unit name
  sharing: { ship: boolean; character: false; detail: false };
  source: { kind: 'pilot' | 'copilot' | 'standing_in' | 'stale' | 'offline' | 'not_shared';
            member?: string; handle?: string; role?: Role; ageMs?: number };
};
```

- **Source, in order:** the ship's Pilot; else the Copilot; else the freshest other seated member ("standing in"). Eligible means: card received within 3 s, carrying at least one ship field, `ship.aboard` not `NOT IN SHIP`, and the member's own card `state` not `DOWNED` or `DEAD` (0.4.1). Only members seated in that ship are ever used.
- **With no eligible source:** if the Pilot's card was received within 3 s and its `state` is `DOWNED` or `DEAD`, the source is still `pilot` (with the Pilot's ship fields when they share them and are aboard, else none), so the card reads "via <handle> (Pilot)" and the viewer shows the Pilot's state (0.4.1). Else the last live values stay as `stale` with `ageMs` (shown greyed, "no report for N s") for up to 10 s after the last live card, then `offline` with no fields. When seated members are reporting but none shares ship fields, `not_shared`.
- **Status:** a ship card carries no `state`. The viewer shows a `pilot`, `copilot` or `standing_in` card as UP, or as the source's own state when the source member's fresh card says `DOWNED` or `DEAD` (the viewer receives that card, since the ship card's audience is inside it); `stale` and `offline` as OFFLINE; `not_shared` as UNKNOWN.
- **Labels** (`ShipSource::label`): `via <handle> (Pilot)`, `via <handle> (Copilot)`, `via <handle>, standing in`, `no report for N s`, `OFFLINE`, `ship status not shared`.
- **Consent:** only the source's ship fields are copied; its character fields and state stay on its own card. The relay logs none of the fields.
- **Audience:** `ship_card_audience`, always a subset of the source's own card audience. For a fighter (a squadron's ship), the pilot's own card and the ship card carry the same ship fields.
- **"Not aboard"** is a heuristic only (the stream has no vehicle instance id): a viewer may flag a crew member whose `ship.class` or `ship.name` differs from the ship card's, never block.
- Hardpoint accepts a `ship:` card only over its server connection, from a relay or a peer-to-peer host (0.4.2; before, from a relay only; a host on 0.4.2 builds none), and checks it carries ship fields and a source only.

### 4.11 Roll-ups

`EventStructure::rollup_members` lists who a unit's roll-up counts, and `rollup_as(UnitKind::rollup_label(), statuses)` writes its text:

| Unit | Counts | Text |
|---|---|---|
| ship | every seat | `5/6 Crew up` |
| fleet | every seat on its ships | `11/12 Crew up` |
| squadron, wing | pilots only (copilots show on their ship's card) | `3/4 Pilots up, 1 downed` |
| squad, ground | soldiers | `7/8 Soldiers up` |

A ship card counts as one ship in a fleet's ships-ready count; its crew are counted through their own cards.

### 4.12 Crew sharing (fleet-proto 0.5.0)

A shared ship's plan (grid, placements, route) and its ledger entries go only to the ship's crew, which the ship's owner (the pilot who opened the shared ship) picks from the session's members. They are end to end encrypted to each crew member, so the server relays a crew line it cannot read unless it is crew itself. **Peer to peer, or a CIC relay that lists `crew`:** a relay whose welcome does not list it (fleet-proto 0.4.2) is never sent a crew key or a crew line, and the crew picker says "This CIC relay needs an update for ship sharing; a peer-to-peer session works now". Through a relay the `from` is the member's user id (`joined.member`), the crew key is signed over the relay's event id, and candidates come from the hosted roster, which shows only the members the player's units allow. Source: `fleet_proto::crew`; Hardpoint's model `crates/sc-service/src/fleet/crew.rs`.

**Negotiation.** A side sends `crewKey` or `crew` only over a connection where both hellos listed `crew` (the welcome's `capabilities` has it). A fleet-proto 0.4.2 side (Hardpoint v0.1.1, a CIC relay before 0.2) closes on a line type it does not know, so:
- a new host never sends a crew line to a member that did not offer `crew`, and that member stays connected;
- a new member of a host that did not offer `crew` sends none, and its crew picker says sharing is not available;
- the roster's `crew` field is ignored by an older side, as any unknown field.

**Messages.**

```ts
// client, after joined: this connection's crew key
{ type: 'crewKey', key: string, sig: string }
type CrewKey = { key: string; sig: string };   // X25519 public key and ed25519 signature, base64url
// either way: one part of a crew message
{ type: 'crew', from: string, to: { member: string; key: string }[], msg: number, part: number,
  parts: number, eph: string, data: string, sig: string }
```

**The host routes, never broadcasts.** A `crew` line goes to the connections of the members `to` names that took `crew`, never to the sender, never to anyone not named; it is dropped when `from` is not the sender's member id or `to` names more than 16. Nothing is queued for a member who is not connected, nothing is kept, and the logs carry counts only. A `crewKey` is checked against the member's identity key and this event's id before it goes in the roster.

**Who may share, and what end to end means.** Any two members of the same session or open event may share a ship; the unit structure that decides who sees whose card does not apply to crew lines and is not a privacy boundary for them. The encryption holds against a server that follows this protocol, its logs, its disk and anyone who reads them. It does not hold against a server that lies about who a member is: the roster's identity keys come from the server (in hosted mode the CIC relay vouches for them), and a receiver's signature check against the roster's key stops a forged part, not a lying roster. A later Hardpoint could pin each member's identity key across sessions and warn on a change.

**Keys.** Each member makes a fresh X25519 key pair per connection, held in memory only, and signs its public key with its ed25519 identity key over `len‖"hardpoint-crew-key-v1"`, `len‖event id`, `len‖key` (each field with a 4-byte big-endian length). The identity keys are never converted for key agreement. A receiver uses a crew key only when the roster entry's identity key verifies it, so trusting a crew key is the same as trusting the member's fingerprint.

**Sealing** (`crew::seal`, one message to up to 16 recipients):
1. A fresh 32-byte content key `K` and a fresh ephemeral X25519 key `e`.
2. Header `H` = the fields `"hardpoint-crew-part-v1"`, event id, `from`, `msg` (u64), `e.pub`, length-prefixed as above.
3. For each recipient with crew key `R`: `S = X25519(e, R)` (a non-contributory result is refused), `W = HKDF-SHA256(salt = e.pub‖R, ikm = S, info = "hardpoint-crew-wrap-v1")`, and `to[i].key = ChaCha20-Poly1305(W, nonce 0, aad H).seal(K)`.
4. The plaintext cut into parts of at most 32 KiB (at most 32 parts, so 1 MiB): `data = ChaCha20-Poly1305(K, nonce = part as 12-byte big-endian, aad H‖part‖parts).seal(chunk)`. `K` is used for one message only.
5. Each part signed with the sender's identity key over `H‖part‖parts‖(member‖key)*‖data`.

With 16 recipients a part line stays under 50 KiB, inside the 64 KiB frame. A receiver checks the signature against the roster's identity key for `from`, unwraps `K` with its crew secret, opens the part, and puts the parts back together per (`from`, `msg`). `msg` rises per sender; a message at or below the last one completed from that sender is dropped, so a line played again changes nothing. A message sealed to a member's old crew key (before a reconnect) cannot be opened; the owner sends the whole state again to a member whose crew key changed.

**The plaintext** is `{ schema: 1, body }`, JSON, with `body` one of:

| `kind` | From | What |
|---|---|---|
| `ship` | the ship's owner | `ship`, `name`, `owner`, `crew` (owner not included), `plan?`, `entries: { owner, entries }[]`: the whole state, to a member added, after a change of crew, or to a member with a new crew key |
| `plan` | any crew member | `ship`, `plan`: the plan as it is now |
| `entries` | a crew member (their own), or the owner (only to take another's off) | `ship`, `owner`, `entries?` (absent: taken off) |
| `off` | the ship's owner | `ship`, `reason`: `removed` (to the member taken off) or `closed` (to the crew) |
| `leave` | a crew member | `ship`, `take`: with `take`, their entries come off too |

`plan` and `entries` are opaque here: the cargo data model's own versioned JSON. A member who leaves or is removed has their entries kept aboard, marked with them, until they or the owner take them off; their own ledger is theirs. Several shared ships may run in one session, each with its own crew.

**Kept:** in memory only, on the crew, for the live session: the ships go when the member leaves the fleet, joins another event, is refused, or the host says `bye`; a dropped connection being tried again keeps them. The host and members not on the crew keep nothing.

### 4.13 The contract board (fleet-proto 0.6.0)

An owner shares one cargo contract at a time to everyone in a CIC event ("Share to CIC" in the Cargo tab, off until pressed); others may ask an owner to share a contract in game. CIC only: a peer-to-peer host does not offer `contracts` or `ask`. Source: `fleet_proto::contracts`; design `2026-12-20-contract-board-design.md`.

**Negotiation.** A side sends a board message only over a connection whose welcome lists `contracts`, an ask message only where it lists `ask`, and `contractRefused` only where the hello lists `share-refused` (0.6.1). An older side (fleet-proto 0.5.0: Hardpoint 0.2, CIC before 0.3) closes on a line type it does not know, so a new relay sends an old Hardpoint nothing of the board, and a new Hardpoint sends an old relay nothing: its Share button says "This CIC can't show contracts yet" (or "Needs a CIC server" peer to peer). `CARD_SCHEMA` and `FieldValue` are unchanged: the board is not a card field.

**Messages.**

```ts
type StepState = 'todo' | 'loaded' | 'delivered';
type Status = 'done' | 'traveling' | 'delivering' | 'loading' | 'todo';
type Kind = 'direct' | 'multiDrop' | 'multiPickup' | 'mixed';        // `kind`: `type` is the tag
type Step = { id: number; n: number; commodity: string; scu?: number; pickup?: string; drop?: string; state: StepState };
type Location = { place?: string; heading?: string; arrivesAtMs?: number };   // names only
// owner -> relay on Share to CIC and Update CIC; relay -> each member with `contracts`, stamped
{ type: 'contractShare', share: string, owner?: string, handle?: string, unit?: string, letter: string,
  title: string, kind: Kind, giver?: string, ship?: { class: string; module?: string; name?: string },
  status: Status, steps: Step[], done: boolean, location?: Location,
  awaySinceMs?: number }                                              // relay only: the owner's link is down (0.6.1)
// owner -> relay, marks only, for steps the row has
{ type: 'contractProgress', share: string, steps: { id: number; state: StepState }[], status: Status, done: boolean, location?: Location }
{ type: 'contractUnshare', share: string }        // owner: stop sharing; relay: the row is gone
{ type: 'contractRemoved', share: string }        // relay -> the owner only: an admin removed it
{ type: 'contractRefused', share: string, reason: 'boardFull' | 'shareLimit' }   // relay -> the owner only, with `share-refused` (0.6.1)
{ type: 'ask', share: string }                    // asker -> relay
{ type: 'ask', share: string, id: string, from: string, forMs: number }   // relay -> owner
{ type: 'askReply', id: string, answer: 'share' | 'notNow' | 'mute' }    // owner -> relay
{ type: 'askAnswer', share: string, answer: 'share' | 'notNow' | 'noAnswer' | 'notTaking' | 'busy' }  // relay -> that asker only
```

**Location** rides in `contractShare` and `contractProgress` only while the owner's one tick "Include my location and heading on my shared contracts" is on (it starts on, and is kept per owner). Absent: "not shared". Present with no `place`: the tick is on but the owner's telemetry is stale ("not known"); no last-known place is ever sent. `heading` is the quantum destination's name and `arrivesAtMs` the arrival time worked out once per destination; never coordinates or `remaining_distance_m`. A status of `traveling` is sent only while the owner's telemetry is fresh and in quantum travel; with the tick off, the word alone.

**Limits.** 8 shares per owner, 24 steps each, a title of 60 characters, names of 40 (a location's place 83: two names and a separator); a share or progress line over 8 KiB is refused; 20 a burst then 10 a second per connection, past which they are dropped; the sender coalesces a run of taps into one send. Share ids are random (8 to 64 of `A-Za-z0-9_-`), never the game's contract or mission id.

**The relay authorises and keeps it in memory only.**
- `contractShare` only from a member attached to the event; the relay stamps `owner` (member id), `handle` (CIC handle) and `unit` (their seat's unit name) from the connection and never from the message. A share id another member owns is refused; an update keeps its owner (by member id, so a reconnect keeps it).
- `contractProgress` and `contractUnshare` only from the share's owner, for a share on the board; progress names only step ids the share has, in a known state. For a share not on the board: an id removed by an admin is answered with `contractRemoved`, other ids are dropped.
- **Admin removal** from the CIC page only, by a CIC admin or the event's admiral: the row goes, `contractUnshare` to everyone, `contractRemoved` to the owner. Removed ids are kept for the event: a later share or progress with one is answered `contractRemoved`. A new Share to CIC is a new id, so re-sharing works.
- A row goes when its owner stops sharing, is removed from the event, or the event ends; nothing is written to disk.
- **Owner away** (fleet-proto 0.6.1). When the owner's last connection in the event drops (lost, silent for 30 s, too far behind, or replaced by a new one), their rows stay for `AWAY_MS` (2 minutes) and go out again to every member with `contracts` and every page stream, stamped `awaySinceMs` (the relay's clock, when the link went). Back within the window by member id, or on a new connection that replaces the old one, each row waits 12 s (`CONFIRM_MS` in the relay) for the owner to send its `contractShare` again (Hardpoint resends about 300 ms after joining). The resend confirms the row: its id, open asks and admin removals are as they were, the asks the owner was shown for it are shown again, and it goes out once more without `awaySinceMs`. Until then it keeps its away look and an ask for it is answered `busy`. A row not sent again in the 12 s goes as `contractUnshare`, as if unshared: a share stopped while the link was down does not come back. Not back in time, the rows go as `contractUnshare`. A `bye`, a kick, a removal from the event, a disabled account or an ended binding takes them at once. The relay drops an `awaySinceMs` a sender puts on its own share. A side before 0.6.1 ignores the field and sees an ordinary update. An ask to an away owner is answered `busy`.
- **Refused shares** (fleet-proto 0.6.1). A new share id is not put on the board when the owner shares 8 already (`shareLimit`) or the event's board holds the relay's most rows (`boardFull`; CIC keeps at most 160, so every row reaches a joining member). An update to a row already on the board is never refused for these, with one exception: a resend after a reconnect when the owner already has 8 confirmed rows takes that row off and is answered `shareLimit`. Rows waiting for a resend count toward a new share's limit up to 16, so reconnecting without resending cannot fill the board. The relay answers the owner with `contractRefused` only over a connection whose hello lists `share-refused`; to any other connection (every side before 0.6.1, and a 0.6.0 side that lists `contracts` but not `share-refused`) it sends nothing, as before, and the connection stays. A reason a side does not know reads as `other`. Hardpoint shows it on the contract: "CIC board is full" or "share limit reached".
- On joining, a member with `contracts` gets one `contractShare` per row (never one aggregate), then each change; the owner is not sent its own rows back.
- **Asks** (from Hardpoint with `ask`, or the CIC page): only from a member of the event, for a share on the board that is not the asker's own and not done. One open ask per asker per share; the owner is shown at most 3 at once (`ask` to the owner), then a queue of 10, then `busy`; at most 10 asks a minute per asker (then `busy`); after `notNow` the same asker's next ask for that share within 10 minutes is answered `notNow`; an open ask ends after 10 minutes with `noAnswer`, as do all of a share's asks when it goes; a mute lasts the event, and every ask to a muted owner is answered `notTaking`. `askAnswer` goes only to the asker's own connections and page streams. The owner drops an ask line `forMs` after it arrived, or when the share goes.

## 5. Relay (relay protocol 1)

**Source of truth:** `crates/sc-service/src/relay/` (`wire.rs` the messages, `handshake.rs` the link, `pairing.rs` the pairing) and `crates/sc-service/src/portal/policy.rs` (what a companion page may do). The game PC (side `G`) dials the companion (a laptop, side `K`), which listens on TCP port 47521 by default (`relay.port` in `app-settings.json`). One JSON object per line over TLS 1.3, at most 4 MiB a line, UTF-8, field names camelCase, absent optional fields left out.

**Who may connect:** any reachable address. There is no address filter: the security is the pairing and the pinned relay keys. Each machine keeps one peer in `relay-peers.json` (`{ schemaVersion: 1, peers: [{ name, key, lastAddress?, pairedAt, role: 'game' | 'companion' }] }`) and its own relay key in `relay-identity.key` (Ed25519 seed, user-only file, never the fleet key).

**Versions:** both apps must be the same version (`app`, the Hardpoint version) and speak relay protocol 1. Otherwise the side that sees it sends `refused { reason: 'version', game, companion }` with both versions and closes, so each side can say which to update.

### 5.1 TLS

The companion's certificate is self-signed, made at each start, and not checked. Both pairing and link proofs are bound to 32 bytes exported from the TLS session with the label `EXPORTER-hardpoint-relay-v1` (no context), so a party that terminates TLS in the middle has two different bindings and fails every proof. The labels and domain tags are not the fleet protocol's, so no relay proof is a fleet proof.

### 5.2 Pairing

The companion's user turns on companion mode and asks for a code: 8 digits, shown as `4821 7730`, good for 2 minutes. The companion accepts `pairHello` only while a code is shown. The game PC's user types the companion's address and the code.

```ts
// G to K, then K to G. spake: this side's SPAKE2 message (Ed25519 group), base64url.
{ type: 'pairHello', protocol: 1, app: string, name: string, spake: string }
// G to K first; K answers with its own only after G's checks out.
{ type: 'pairProof', key: string, mac: string, sig: string }
{ type: 'pairDone' }     // K to G: the companion's user pressed Pair
```

- SPAKE2 (`spake2` 0.4, RustCrypto): G is side A, K side B; the password is the 8 digits; the identities are `"hardpoint relay pair v1\0"` plus the side byte (`G`, `K`) plus the TLS binding.
- `mac` is HMAC-SHA256 under the SPAKE2 key, `sig` the side's relay key signing, both over: the tag, the side byte, the binding, each SPAKE2 message (G's, then K's) with its length as 4 bytes big-endian, and the side's relay key.
- A wrong code gives each side a different key, so G's `mac` fails on K: K sends `refused { reason: 'pairing-failed' }`, which does not say which side was wrong. Three failures burn the code (`pairing-burned` until a new code); one attempt per source address per 5 s (`busy`); no code shown, or it expired: `pairing-closed`.
- After the proofs K shows the game PC's name and key fingerprint with Pair and Cancel; Pair sends `pairDone`, Cancel or the code running out sends `refused { reason: 'cancelled' }`. Each side then keeps the other's key, replacing any peer of that role. A name is the other side's word: control characters are dropped and it is capped at 64 UTF-16 units; the user may rename it.

### 5.3 Link

```ts
{ type: 'relayHello', protocol: 1, app: string, key: string, nonce: string, proof?: string }  // G: no proof; K: with proof
{ type: 'relayProof', proof: string }    // G to K
{ type: 'relayWelcome' }                 // K to G: the link is up
{ type: 'refused', reason: 'not-paired' | 'version' | 'pairing-closed' | 'pairing-failed' | 'pairing-burned' | 'busy' | 'cancelled' | 'protocol', game?: string, companion?: string }
```

1. G sends its hello. K refuses a key that is not its paired game PC (`not-paired`, before anything else) and a version mismatch.
2. K answers with its hello and its proof: its relay key signing the transcript with side byte `K`.
3. G refuses a key that is not its paired companion (it says "not paired at <address>": the address may now be another device), checks the proof, and sends its own (side byte `G`).
4. K checks it and sends `relayWelcome`.

The transcript: `"hardpoint relay link v1\0"`, the side byte, G's nonce, K's nonce (32 bytes each), G's key, K's key (32 bytes each), the TLS binding. A proof verifies for one link and one side only. Each step must come within 10 s.

### 5.4 Streams

After the welcome both sides send these until the connection closes.

```ts
{ type: 'open', stream: number, kind: 'page', client: string }   // K to G: a page opened
{ type: 'data', stream: number, text: string }                   // both ways: one page message
{ type: 'close', stream: number, reason?: string }               // both ways
{ type: 'ping', t: number }              // G to K every second; G's clock, ms
{ type: 'pong', t: number, at: number }  // K to G; at: K's clock when it answered
```

- `text` is one message of the portal protocol (sections 2 and 2a), unchanged, both ways. G runs a portal session per stream; its pushes and results come back as `data`. The page's hello stays on the companion, which checks its own page token; G names the session `<companion name>/<client>`.
- At most 8 streams per link (`close` with a reason past that); a `data` over 1 MiB closes its stream. A link that hears nothing for 5 s is lost.
- The companion stamps `sentAt` (its clock, ms) on `press`, `hold.start`, `set`, `mode` and `run`. G turns it into its own time with the offset measured from `ping` and `pong` (the midpoint of the round trip), and answers one more than 1 s old, or unstamped, with `{ ok: false, status: 'stale' }`. This guards against lag only: the companion could stamp anything, so G's hold timer and caps are what protect the game.
- A confirmed `press` goes on from the companion no sooner than 1650 ms after its `hold.start` (the service's 1500 ms plus a 150 ms margin for jitter between the two); G still times the hold itself.

### 5.5 What a companion page may do (on G)

Everything a local page may, through the same session: status, values, dashboards, themes, times, the fleet panel as G's user sees it (G's fleet link and identity; the companion keeps none of its own), actions with the hold G times, dashboard editing, export and import, sequences, and fleet join, connect, leave and consent. A change to the fleet or what is shared shows for 10 s on G's title bar. The fleet panel's "Open in CIC" opens on the companion, never on G: the page asks its own app bridge (`openUrl`, which is the companion's Hardpoint app and opens the companion's browser), and a page in a plain browser follows the link to a new tab (`noopener`). On top of a local page's limits:

| Refused | Answer |
|---|---|
| `dash.setPlacement`, `dash.setBezel` (G's displays and controllers) | `{ problems: [...] }` |
| `relay.*` (pairing is set on each machine itself) | `{ problems: [...] }` |
| More than 5 actions a second across the whole link | the per-page cap's answer |
| An action stamped more than 1 s ago, or not stamped | `{ ok: false, status: 'stale' }` |

### 5.6 When something drops

| What | What happens |
|---|---|
| The companion goes away (sleep, Wi-Fi, quit) | G's sessions for its streams end, holds with them; G retries with the fleet backoff (1 s doubling to 30 s) and its title says "connecting to <name> (retry in N s)" |
| G goes away | The companion's pages get `error: 'Lost the link to <name>'` for every request still open, a `relay` push without `via`, and their socket closes; they reconnect and show that the game PC is not there; nothing is queued or replayed |
| The link comes back | Each page's socket closes once more and it reconnects to a fresh session on G: no hold carries over, so a `press` with `confirmed` from before is `needs-confirm` |
| A refusal (`not-paired`, `version`, a key that is not the pin) | G stops dialling and says why; Connect tries again |

## Contract tests

The tests live in `crates/sc-service/contract/` and use only the wire: `contract.test.mjs` starts the built binary on a fake game, or checks a running one given its address and bus file. The Stream Deck plugin's bus-client cases live in the plugin repo (see `crates/sc-service/contract/PLUGIN-CASES.md`).
