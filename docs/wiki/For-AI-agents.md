# For AI agents

A summary of Hardpoint and the facts a tool needs to install, run or integrate with it. Each fact
comes from this repository's code and docs; the linked page holds the detail.

## Summary

Hardpoint is a Windows desktop app for Star Citizen (`hardpoint.exe`, a Rust application). It
reads the game's telemetry service (an official feature of Star Citizen 5.0), shows player-built
dashboards in native windows, and is a fleet client for a CIC relay or a peer-to-peer fleet
hosted by another Hardpoint. Besides telemetry it reads five allowlisted contract line types from
the game's log (on by default, with an off switch) and, on a user's press, one picture of the game
window for the contract panel. It presses no keys and changes no game files. Latest release:
0.4.2. Since 0.1.1 it added the Cargo and Map tabs, ship crew sharing (peer to peer, and through a
CIC relay that offers it), the CIC contract board (Share to CIC, Contracts on CIC, asks), widgets
drawn from JSON files in four layers (themes, actions, types and widgets; one add list entry per
thing, its types as choices), a debug log, and sharing of
any value its `actions.json` entry marks shareable. Licence: Apache 2.0, Copyright 2026 Spy Incognito Games. Hardpoint is an
independent project, not made, endorsed or supported by Cloud Imperium Games.

## Components

| Component | What | Source |
|---|---|---|
| `hardpoint` (`hardpoint.exe`) | The desktop app: the control service in-process, dashboard window, detached tabs, bezel buttons, tray icon. Headless off Windows | [`crates/sc-app`](../../crates/sc-app/README.md) |
| `hardpoint-service` | The service on its own, without windows: local bus, pages, fleet client | [`crates/sc-service`](../../crates/sc-service/README.md) |
| `fleet-proto` | The fleet wire protocol, shared with the CIC relay; tagged `fleet-proto/v<version>` | [`crates/fleet-proto`](../../crates/fleet-proto/README.md) |
| `sc-game` | gRPC client for the game's telemetry service, replay and scrub | [`crates/sc-game`](../../crates/sc-game/README.md) |
| `sc-core` | State model, values, catalog, engine and sequences | [`crates/sc-core`](../../crates/sc-core/README.md) |
| Hardpoint Fleet Status | Optional read-only Stream Deck plugin (TypeScript) | [`streamdeck`](../../streamdeck/README.md) |
| `fleet-sim` | Test tool: demo fleet members against a CIC relay. Not shipped | [`tools`](../../tools/README.md) |

## Install

- Platform: Windows. No installer; one exe.
- Game prerequisite: Star Citizen 5.0 LIVE with the telemetry service on. It is off by default.
  Either the in-game options (Options > Comms, FOIP, VR & Head Tracking: Game Telemetry, Game
  Telemetry Actions) or `user.cfg` in the game installation folder (create it if missing):
  `server.game.telemetry.enabled = 1` and `server.game.telemetry.trigger.actions.enabled = 1`
  (the second lets actions reach the game). The game PC serves it on `127.0.0.1:2942` by default.
- The game requires a passphrase. It makes one if empty and keeps it in the game profile
  (`<install folder>\<channel>\USER\Client\<n>\Profiles\default\attributes.xml`, attribute
  `GameTelemetryPassphrase`); also shown in the game as Game Telemetry Passphrase. Hardpoint takes it from
  `SC_TELEMETRY_PASSPHRASE`, else its own setting (Settings > Game connection), where "Find it
  for me" reads the profile only when pressed, or the user pastes it. Never logged, shown or sent
  anywhere except to the game. An agent should not read, print or store it.
- Install folder (the one holding `LIVE`): a folder typed in Settings > Game connection, Game
  install folder (`gameInstallFolder` in `app-settings.json`) wins; else the running
  `StarCitizen.exe`'s folder; else the folder last found from it (`gameInstallFolderFound`); else
  `C:\Program Files\Roberts Space Industries\StarCitizen`. The RSI Launcher is not read. Settings
  and the Cargo tab's gear (Sources, while the log switch is on) show the folder with its source: "set by you", "found from
  the running game", "found from the game when it last ran" or "the default folder". Find it for
  me and the game-log reader use it. With no log there: "No game log found in <folder>: set the
  install folder under Settings > Game connection."; else the gear names each channel's
  `Game.log`.
- Connection: on the game PC, or from another PC in one of two ways. Direct: Hardpoint connects
  to the game PC's `ip:port` (Settings > Game connection, Game address; default
  `127.0.0.1:2942`) with the passphrase; needs `grpc.client.server.external = 1` in `user.cfg`
  before the game starts (tested on 5.0 LIVE: the game then listens on all interfaces, port
  2942; changing Local Services Access in the menu while the game runs did not take effect); not encrypted, so trusted
  networks only; a refusal makes Hardpoint offer companion mode. Companion: Hardpoint on the game PC is the
  host and relays to the other PC; works regardless.
- Release assets (`.github/workflows/release.yml`, on a `v*` tag): `hardpoint-windows.zip`
  (`hardpoint.exe` with the `shipped` folder of catalog, widget, retire and theme files beside it),
  `hardpoint.exe` (runs on its built-in copy of those files),
  `games.spyincognito.hardpoint.fleet.streamDeckPlugin`, `SHA256SUMS`. Repository:
  `github.com/SpyIncognito/cic-hardpoint`.
- Verify: `Get-FileHash .\hardpoint.exe -Algorithm SHA256` equals the `SHA256SUMS` line
  (case-insensitive). Build provenance:
  `gh attestation verify hardpoint.exe --repo SpyIncognito/cic-hardpoint`.
- Not code-signed: Windows SmartScreen may warn on first run.
- Build from source:
  `cargo xwin build --release --target x86_64-pc-windows-msvc -p sc-app`, output
  `target/x86_64-pc-windows-msvc/release/hardpoint.exe`; `tools/build-release.sh` does the same
  with build paths remapped. See [Install and set up](Install-and-setup.md).
- One instance at a time; starting the same build again brings the running one's dashboard to
  the front. Starting a different build asks the user whether to close the running one (Yes) or
  show it (No). Edit > Settings > All tabs > This build names the version, commit and build time;
  the window title is "Hardpoint" in every build. Settings in the top bar outside edit mode, a
  `#settings` link, and the status pill while "Waiting for the game" or "Telemetry off" open the
  game connection only.

## Command line and environment

- `hardpoint --help`; `--no-splash` skips the splash.
- `hardpoint-service [--port N] [--game HOST:PORT | --replay FILE.jsonl]`.
  - `--port N` or `SC_MIP_PORT`: pages on `127.0.0.1:N`, default 47520; 0 picks a free port.
  - `--game` or `SC_GAME_ADDRESS`: the game's telemetry server, default the local game.
  - `SC_TELEMETRY_PASSPHRASE`: the game's telemetry passphrase; used before the saved setting.
  - `--replay FILE`: play a recording in a loop instead of the game.
  - `SC_CONTROL_BUS_FILE`: where the bus file is written.

## Ports

| Port | Direction | What |
|---|---|---|
| `127.0.0.1:2942` | Outgoing | The game's telemetry service (gRPC), on the game PC |
| Game PC `ip:2942` | Outgoing, direct connection only | The game's telemetry service from another PC; not encrypted |
| `127.0.0.1:47520` | Local | `hardpoint-service` pages and portal WebSocket (`/`, `/portal`, `/dash`) |
| `127.0.0.1`, port from the bus file | Local | The local bus (WebSocket) |
| TCP 47522 | Incoming, only while hosting | Peer-to-peer fleet hosting (port can be changed) |
| TCP 47521 | Incoming, only on a companion | Companion mode (`relay.port` in `app-settings.json`) |
| CIC fleet port (from the connection code) | Outgoing | Joining a CIC event |

## Files and data locations

Settings folder: `%APPDATA%\Hardpoint` (Linux: `$XDG_CONFIG_HOME/hardpoint`).

| File | What |
|---|---|
| `dashboards.json` | Dashboards, tabs and widgets (file version 2 as 0.1.1 writes it, 3 when a tab is wider than 24 columns, 4 with a format 1 file widget, 5 with a widget stored as widget and look, which every widget added in 0.4.2 is; a dated `dashboards.json.v<n>-<date>.bak` is kept before the first write of a day in a version above the one on disk) |
| `actions.json`, `types.json`, `themes.json`, `widgets\*.json` | The user's widget format 3 files ([`docs/widget-format-v3.md`](../widget-format-v3.md)), merged with the shipped ones by id; up to 4 MiB each. A shipped type, widget or theme id is refused; `actions.json` may change `hold`, `inSeat`, `shareable`, `label`, `short` and `category` on a shipped entry. Paths are telemetry paths only; a `source`, `file` or `log` key is refused. This PC loads every valid file; the list a companion gets is capped at 1 MiB ([Making widgets](Making-widgets.md)) |
| `images\` | Pictures the user's drawings use |
| `themes.json` (no `format`, a `schemaVersion`) | Themes the 0.1.1 theme editor saved: still loaded, and noted in the load report |
| `themes\<id>.json` | The user's theme files |
| `catalog\` | The user's `groups.json` (add list headings) and `schema-additions.json`. A format 1 `values.json`, `actions.json` or `states.json` there is not read; the load report names each under Refused with the convert command |
| `widgets\<folder>\widget.json`, `widgets\*.json` with `"format": 1` or `2` | Not read; named in the load report with the convert command, `python shipped/tools/convert-format3.py player "<settings folder>"` (Python 3), which moves the old files to `format2-old\` |
| `sequences.json` | Sequences saved by 0.1.1: still loaded and run by id; the convert command turns them into `widgets\sequences.json`, writing an edited built-in sequence as `seq.<id>.mine` named "(yours)" (a load report note; a button set to the built-in still runs the shipped steps), leaving out a built-in left unchanged; it adds to a format 3 file already there by id, and on a clash stops before writing or moving anything and names it |
| `hardpoint-debug.log`, `hardpoint-debug.log.1` | The debug log, written only while `debugMode` is on: action presses, sends, game replies, refusals and data reads, one line each; rolls over at 2 MiB, one older copy |
| `app-settings.json` | `splash`, `relay` (`mode`: `off`, `relay`, `companion`; `port`), `time` (`zone`, `clock`), `debugMode` (default false) |
| `ship-support.json` | Which functions each ship reports |
| `fleet-identity.key` | The player's fleet key (private) |
| `fleets.json` | Joined fleets: address, server key, handle, never a code |
| `fleet-consent.json` | What the card sends |
| `fleet-view.json`, `fleet-layout.json` | Fleet panel groups and fields; Fleet tab layouts |
| `fleet-bans.json` | Players banned while hosting |
| `relay-identity.key`, `relay-peers.json` | Companion pairing |
| `recordings\` | Telemetry recordings, scrubbed |
| `cargo.json`, `cargo-places.json` | Contract ledger (items the user added via "+ Add item" are marked, and the game updates only their progress), grid plans and event mode; places learned from telemetry |

Shipped files: a `shipped` folder beside `hardpoint.exe` (`format3\` with `themes.json`,
`actions.json`, `types.json` and `retire-types.json`; `format3\widgets\`; `catalog\`; `retire\`;
`themes\`; `tools\convert-format3.py`) is read at start and on Reload files. The RSI and Drake
themes come from `themes\rsi.json` and `themes\drake.json`; `format3\themes.json` adds only the
shared font list and their role fonts. A file there is used
over the exe's built-in copy, and a missing one falls back to it. A user's file may not reuse a
shipped type, widget or theme id.

`app-settings.json` also holds the game connection (`gameAddress`, `gamePassphrase`,
`gameInstallFolder`, `gameInstallFolderFound`) and the switches (`contractLogReader`, `contractCapture`, both default true).

Dashboard tabs: 24 columns unless a widget lies past them; then the tab keeps `columns` (25 to 96).
`rows` (4 to 48) and `columns` both follow the widgets; the service sets `rows` and does not read
a saved value, and there is no Min rows field. A
dashboard with every tab within 24 columns and only 0.1.1 widget kinds writes no `columns` and
`schemaVersion: 1`, exactly as 0.1.1. A wider one exports as `schemaVersion: 2`; one with a widget
stored as widget and look (every widget added in 0.4.2) as `schemaVersion: 5`. 0.1.1 reads only
`dashboards.json` version 2, refuses a newer file and leaves it unchanged. 0.1.1's import of a
`schemaVersion: 5` export flags the newer schema and skips every widget of kind `widget`. In use a tab keeps its cell size and a smaller window
scrolls ([`PROTOCOL.md`](../../PROTOCOL.md), "Tabs wider than 24 columns").

Port locks widget (`v_lock_all_ports`, file `pages/format3/widgets/port-locks.json`): Lock sends
`v_lock_all_ports`; Unlock sends `v_unlock_all_ports`, which `actions.json` sets to hold 1.5 s. The
game reports no port lock state, so its light shows the last of the two the game accepted (LOCKED or UNLOCKED;
a refused send changes nothing), never the ports' real state (`crates/sc-service/src/ports_sent.rs`). The light is the control's last press, which the service keeps and
pushes with the values (`presses`): the same in every window, set by a send from any window or
the Stream Deck, kept across Reload files, empty until one is sent and again after a restart or
once the player is out of the seat (both port lock actions are `inSeat`). The ATC types (`atc-framed`, `atc-teal`, `atc-line`)
are for `v_atc_request` and `v_atc_loading_area_request`.
They show REQUEST SENT for 1.5 s once the game took the press. The game does not report ATC's
answer, so there is no granted or cleared state.

Widgets (widget format 3, [`docs/widget-format-v3.md`](../widget-format-v3.md)): four layers,
`themes.json`, `actions.json` (`actions` sent, `data` read), `types.json` and `widgets/*.json`,
with links one way. Each widget names its data (or a panel's slots), offers type choices (`"*"`
offers every other type that fits), assigns the action for each state that takes one, and names
its `theme`, which 0.4.2 reads but does not draw (a widget draws in its tab's theme). A data entry or action with no widget file gets a generated widget. The add list has
one entry per widget, grouped by `category`; a widget's own actions are its presses, not entries.
Search matches the name, id, group, action names (raw and readable), type names and retired
names; a generated widget's type names match only once its entry is loaded, so a type name
search can miss it. A clean install with no user files lists 233 entries. `hold` and `inSeat` are set on the action (or data entry) only, never on a widget, type,
theme or board; a press holds when the action it sends holds; as shipped 11 actions hold. A
sequence is a widget on a sequence type; an action set to hold cannot be a step, so a sequence
never holds. An `inSeat` control greys and does not send while the game reports the player out of
a vehicle. An action not in `actions.json` loads (a note in the load report, with the closest id)
and is sent as written. Reload files (`widgets.reload` on the portal) rereads every shipped and
user file; the load report lists refused files and notes with file, place and reason. A board
widget whose file is broken shows BROKEN and cannot be pressed; one on a shipped file's last good
version or built-in copy shows LAST GOOD or BUILT-IN COPY. The game sends no power pips, missiles left, monitored space or money, so those show
empty or NO DATA or are left out.

Bus file: `%APPDATA%\sc-key-emulator\bus.json`, `{ port, token, pid, version }`. The Stream Deck
plugin looks for it there.

## APIs and protocols

All defined in [`PROTOCOL.md`](../../PROTOCOL.md). Each message is one JSON object in one
WebSocket text frame.

- Section 1, Bus (version 1): for other processes, such as the Stream Deck plugin; capability
  `fleet.status` is read-only.
- Section 2, Portal and dashboard page messages.
- Section 4, Fleet wire protocol (`fleet-proto`): handshake, connect (hosted CIC), join (peer to
  peer), the unit tree, who sees what, cards, ship cards and roll-ups.
- Section 5, Relay (relay protocol 1): game PC to companion over TLS, SPAKE2 pairing on an
  8-digit code.
- CIC connection code: `cic://<host>:<port>?key=<server public key>&connect=<token>[&event=<id>]`
  ([`crates/sc-service`](../../crates/sc-service/README.md)).

## Health

- The bus file exists and its `pid` is running.
- The dashboard status strip: "Telemetry live", "Waiting for the game", "Telemetry off" or
  "Service not running". A wrong or regenerated passphrase shows in Settings > Game connection:
  "The game refused the passphrase, or none is set. Copy the Game Telemetry Passphrase from the
  game and paste it here, or press Find it for me." A refused direct connection shows "The game at
  {address} did not take the connection. It may only be accepting connections from its own PC"
  and tells the user to add `grpc.client.server.external = 1` to `user.cfg` and restart the game,
  or use companion mode. "Find it for me" not finding the passphrase says "Not found (...)" and
  tells the user to paste it; with no install folder found it also asks for the folder.

## Privacy facts

- A card carries only the fields the player turned on; others are never sent.
- aUEC balance, keybinds and sequences are never put on a card.
- Debug log (`hardpoint-debug.log`, off by default): stays on the PC, never sent to a fleet, relay
  or companion; a companion cannot turn it on. It holds action, reply, refusal and data read lines
  only, never the passphrase or keys.
- Recordings remove the aUEC balance, ship, seat, weapon and preset names, and any player name.
- Shared values beyond the fixed card fields: sent only when the data entry in `actions.json` says
  `"shareable": true` and the player ticks it under What I send, Other values. As shipped no such
  value is offered (every shipped shareable value is a fixed field); a player sets
  `"shareable": true` in their own `actions.json`. At most 96, value
  only. A receiver takes only ids its own `actions.json` defines. Peer to peer between Hardpoint 0.4.2
  players only; a CIC relay carries only the fixed fields.
- CrimeStat is shown to the player only, never on a card. Location is a card field in its own
  consent group, off by default, place names only.
- Game log: only "Contract Accepted" (title, MissionId), "New Objective" (text, MissionId,
  ObjectiveId), ObjectiveUpserted (mission_id, objective_id, state), MissionEnded (mission_id,
  mission_state) and EndMission (MissionId, CompletionType), by field. Never coordinates, kills or player
  names; marker lines never matched; the log folder never shared. Switch: "Read contract lines
  from the game log" (Cargo tab, gear, Sources), on by default.
- Capture: "Screenshot capture", on by default. One press of "Capture contract page", one
  picture of the game window titled "Star Citizen" (setting "Game window title" under the Cargo tab's gear, Sources; not minimized); only the contract panel under
  PRIMARY OBJECTIVES and DETAILS is read; the picture is never saved or sent. Windows and English
  game text only. Never taken by
  itself. Everything works with both switches off.
- Contract board (CIC only, `PROTOCOL.md` section 4.13): a contract goes to everyone in the event
  only on the user's press of Share to CIC, one at a time, at most 8; the relay can read it and
  keeps it in memory only. The grid, box layout and route are never on the board. Location and
  quantum destination ride only while "Include my location and heading on my shared contracts" is
  on (default on), place names only. Needs a relay whose welcome lists `contracts` (and `ask` for
  asks): CIC 0.3.1 or later. When an owner's link drops, the relay keeps their rows for 2 minutes.
- Ship crew sharing: peer to peer, and through a CIC relay whose welcome lists the `crew`
  capability. Only the crew the owner picks get the ship's grid, contracts and route. Negotiated
  by a Hello capability; no fleet protocol major change, so older peers and older relays keep
  working. A relay passes crew lines only between members of the same open event, never reads,
  stores or logs them, and counts only. Against a relay without `crew`, Hardpoint sends nothing
  for crew and the picker says "This CIC relay needs an update for ship sharing; a peer-to-peer session works now". Outside a
  session: "Join or host a fleet session to share a ship". Crew data is end to end encrypted to
  the crew.
- Fleet protocol: 2.3 (Hardpoint 0.1.1 speaks 2.0; 2.3 adds card extras). New features are negotiated by capability, so
  older peers and relays stay connected. The card is the link's heartbeat (at least every 10 s);
  a CIC relay closes a connection silent for 30 s.
