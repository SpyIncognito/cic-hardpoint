# Hardpoint

Your ship's status on your own screens, and your fleet's status beside it, for Star Citizen on
Windows.

## Contents

The user guide (wiki):

- [Home](docs/wiki/Home.md): what Hardpoint is and where to start.
- [Install and set up](docs/wiki/Install-and-setup.md): turn on the game's telemetry, the
  passphrase, the two ways to connect, download, verify, first run, which build you run, the
  settings folder and firewall prompts.
- [Dashboards](docs/wiki/Dashboards.md): tabs, widgets and their types, holds, edit mode and the
  add list, Reload files and the load report, the default layout, themes, cell size, ship
  dashboards, detached tabs, import and export.
- [Making widgets](docs/wiki/Making-widgets.md): fix, change or make a widget in JSON.
- [Cargo](docs/wiki/Cargo.md): the 3D cargo grid for your ship, modules, grid settings and
  auto-place, your contract list, and Share to CIC.
- [Map](docs/wiki/Map.md): a map with your route.
- [Ship crew](docs/wiki/Ship-crew.md): share a ship's cargo, contracts and route with its crew
  (peer to peer, or in a CIC event whose relay offers it).
- [Fleet with CIC](docs/wiki/Fleet-CIC.md): join an org's event with a connection code, what you
  share, the fleet panel, the Fleet tab and Contracts on CIC.
- [Peer to peer](docs/wiki/Fleet-P2P.md): host a fleet from your PC, or join a friend's.
- [Companion](docs/wiki/Companion.md): a paired laptop or tablet as the screen.
- [Stream Deck](docs/wiki/Stream-Deck.md): the Hardpoint Fleet Status plugin.
- [Troubleshooting](docs/wiki/Troubleshooting.md), [Known issues](docs/wiki/Known-issues.md) and
  [FAQ](docs/wiki/FAQ.md).
- [Coming soon](docs/wiki/Coming-soon.md): what we are working on next.
- [For AI agents](docs/wiki/For-AI-agents.md): a summary and the key facts, for tools that read
  the docs.

This README:

- [What Hardpoint does](#what-hardpoint-does)
- [A first session](#a-first-session)
- [What Hardpoint reads, and what it never reads](#what-hardpoint-reads-and-what-it-never-reads)
- [Install](#install)
- [For AI installers](#for-ai-installers)
- [Licence and disclaimer](#licence-and-disclaimer)

## What Hardpoint does

Star Citizen 5.0 has a telemetry service, an official feature of the game. Hardpoint reads it and
turns it into dashboards you lay out yourself: shields, hull, fuel, power, weapons, lamps and
toggles, on your main screen, on a second display, or on a laptop or tablet beside you. Each ship
can have its own dashboard, and Hardpoint switches to it when you board.

![A ship dashboard: status strip, ship systems, toggles, readouts and the shield ring](docs/screenshots/hp-dash.png)

New in 0.4.2: a **Cargo** tab with a 3D cargo grid for your ship and a list of your contracts,
and a **Map** tab with your route. Every widget is now drawn from a JSON file, and each thing in
the game is one widget with its types to choose from: Landing gear is one entry in the add list,
with types from a gear lever to Deploy and Retract keys. New widgets include a heading compass,
quantum and tracked-contract cards, port locks and ATC request buttons, and types such as a
shields ring, a pulse strip and a body figure. A tab's grid grows when you drag a widget past its
edge. In a peer-to-peer
session, or a CIC event whose relay offers it, a ship's owner can share the ship's cargo,
contracts and route with its crew. In a CIC event, **Share to CIC** puts one of your contracts on
the event's contract board, and others can ask you to share it in the game. You can fix, change or
make a widget in JSON and see it with **Reload files**, with no rebuild
([Making widgets](docs/wiki/Making-widgets.md)). Peer to peer, you can share any value you mark
shareable in your own `actions.json`, once you tick it. New installs start with a default layout.

![The Cargo tab: the 3D cargo grid of a Drake Golem OX and three contracts, on demo data](docs/screenshots/cargo-tab.png)

![The Map tab: the Stanton star map with the route, and the route steps beside it, on demo data](docs/screenshots/map-route.png)

Flying with others, Hardpoint is your fleet client. Join an org's event on a CIC
(Combat Information Center) server with a connection code, or host a small
peer-to-peer fleet from your own PC with no server at all. You see each member's status card as
your role allows, laid out by fleet, wing and squad, with roll-ups and alerts for who is down.

![The Fleet tab as the admiral: roll-ups, alerts, ships, squadrons and squads](docs/screenshots/hp-fleet.png)

Why it matters:

- **You choose what you share.** Your card carries only the fields you turn on, and a field you
  leave off never leaves your PC. Your aUEC balance, keybinds and sequences are never put on a
  card. A contract goes on a CIC event's board only when you press **Share to CIC**.
- **Official telemetry, plus a few things you choose.** Every button goes through the game's
  telemetry service. It presses no keys and changes no game files. Besides the telemetry service,
  it reads only the game's log (with its switch on), a picture of the game window (when you press
  **Capture contract page**), your game profile (when you press **Find it for me**) and the
  running game's program path (read only, to find its Game.log). See
  [what it reads](#what-hardpoint-reads-and-what-it-never-reads).
- **One program.** A single `hardpoint.exe`, no installer, settings in one folder you can back up.

How it works: Hardpoint connects to the game's telemetry service with the game's telemetry
passphrase and draws its dashboards in native windows. It runs on the game PC, or on another PC
that connects to the game directly (see [Two ways to connect](#two-ways-to-connect)). Fleet
connections and the companion link use TLS, with keys that each side pins. An optional Stream
Deck plugin shows read-only fleet status keys.

## A first session

1. Turn on the game's telemetry, in the game's options or in `user.cfg`
   ([below](#turn-on-the-games-telemetry)).
2. Download and check `hardpoint-windows.zip`, unzip it, then start `hardpoint.exe`.
3. Give Hardpoint the game's passphrase: press **Find it for me** under **Settings > Game
   connection**, or paste it from the game's options.
4. Start the game. The status strip says **Telemetry live** once the game answers.
5. Press **Edit**, then **Add widget**, to lay out your dashboard, or open the **Cargo** and **Map** tabs.
6. Flying with others: join an event with a CIC connection code, or host or join a peer-to-peer
   fleet.

## What Hardpoint reads, and what it never reads

**What it reads:**

- **The game's telemetry service.** Ship, character, weapons and the rest. This is the official
  telemetry feature of the game, and it is off until you turn it on.
- **The passphrase, from where you put it.** Hardpoint takes the game's telemetry passphrase from
  the `SC_TELEMETRY_PASSPHRASE` environment variable, or else from its own setting on that PC
  (**Settings > Game connection**). **Find it for me** reads it from your game profile, and only
  when you press it. The passphrase is never logged, shown or sent anywhere except to the game. If you save it in Hardpoint, it is kept in `app-settings.json` on that PC.
- **A few contract lines from the game's log.** On by default, with an off switch, **Read
  contract lines from the game log** (on the Cargo tab, under the gear, **Sources**). Hardpoint
  reads only these lines, and only the fields named:

  | Line | Fields read |
  |---|---|
  | "Contract Accepted" | title, MissionId |
  | "New Objective" | text, MissionId, ObjectiveId |
  | ObjectiveUpserted | mission_id, objective_id, state |
  | MissionEnded | mission_id, mission_state |
  | EndMission | MissionId, CompletionType |

- **The contract page, when you ask.** With **Screenshot capture** on (it is on by default, a
  separate switch), one press of **Capture contract page** takes one picture of the game window.
  The window may be behind other windows, but not minimized. Hardpoint reads only the contract
  panel under PRIMARY OBJECTIVES and DETAILS. The rest of the picture is dropped at once, and the
  picture is never saved or sent. Your own snip or pasted text works too.

Everything works with both switches off: telemetry plus typing. The Cargo tab shows this list
the first time you open it:

![The first-run screen of the Cargo tab: what it reads from telemetry, the game log and a capture](docs/screenshots/cargo-first-run.png)

**What it never reads or sends:**

- From the game's log: coordinates, kills or player names. Marker lines are never matched. The
  log folder is never shared.
- A picture is never taken by itself, and no picture is kept.
- Your aUEC balance, keybinds and sequences are never put on a card. Recordings take out your
  aUEC balance and ship, seat and weapon names. The game sends your aUEC balance with its
  telemetry. Hardpoint never shows it, stores it or puts it on a card, and screen capture drops
  the bottom bar, where the game shows it, before reading.
- Your CrimeStat is shown to you only and never put on a card.
- It presses no keys and changes no game files. Besides the telemetry service, it reads only the
  game's log (with the switch on), a picture of the game window (when you press **Capture
  contract page**), your game profile (when you press **Find it for me**) and the running game's
  program path (read only, to find its Game.log).

## Install

Hardpoint is a Windows exe (`hardpoint.exe`) that runs a Rust application. There is no installer:
download it, verify it, and run it. Full steps: [Install and set up](docs/wiki/Install-and-setup.md).

You need a Windows PC that runs Star Citizen 5.0 LIVE.

### Turn on the game's telemetry

The telemetry service is off by default. Turn it on in either place:

- **In the game:** under **Options > Comms, FOIP, VR & Head Tracking**, turn on **Game
  Telemetry**, and **Game Telemetry Actions** for Hardpoint's buttons.
- **In `user.cfg`** in the game installation folder (create the file if it does not exist):

  ```text
  server.game.telemetry.enabled = 1
  server.game.telemetry.trigger.actions.enabled = 1
  ```

  The second line lets actions reach the game, so buttons, toggles and sequences work.

Then give Hardpoint the game's telemetry passphrase. The game makes one and keeps it in your game
profile; it is also under **Game Telemetry Passphrase** in the same options. In Hardpoint, press
**Find it for me** under **Settings > Game connection**, or paste it there. Hardpoint finds the
game's install folder from the running game, so a game on another drive works too; you can also
type the folder there.

Full steps: [Turn on the game's telemetry](docs/wiki/Install-and-setup.md#turn-on-the-games-telemetry).

### Two ways to connect

1. **Direct.** Hardpoint on another PC connects to the game at the game PC's `ip:port`, with the
   passphrase. On the game PC, add `grpc.client.server.external = 1` to `user.cfg`, then start
   the game. In our test on 5.0 LIVE, changing the game's **Local Services Access** option while
   the game was running did not take effect. If the game refuses, Hardpoint says it may
   only be accepting connections from its own PC, and offers companion mode.
   **The game's warning:** this connection is not encrypted. Anyone on the network path can read
   the passphrase and, with actions on, send actions. Use External only on a network you trust.
2. **Companion.** Hardpoint runs on the game PC as the host, and a second PC shows and changes
   things through it. This way works regardless. Its link is encrypted (TLS), so it avoids the
   warning above.

Details: [Install and set up](docs/wiki/Install-and-setup.md#two-ways-to-connect) and
[Companion](docs/wiki/Companion.md).

**Heads-up: the exe is not code-signed.** Windows SmartScreen may show "Windows protected your PC"
the first time. Choose **More info**, check that the name is `hardpoint.exe`, then **Run anyway**.
Because there is no signature to vouch for the file, check its hash first (below): it is how you
know the exe you run is the one the release built.

### Download and verify a release

Releases are on the repository's
[Releases page](https://github.com/SpyIncognito/cic-hardpoint/releases). A version tag (`v*`)
builds each release on a GitHub-hosted Windows runner (`.github/workflows/release.yml`), with no
secrets and no code signing. Each release holds:

| File | What |
|---|---|
| `hardpoint-windows.zip` | The app, `hardpoint.exe`, with the `shipped` folder beside it: the widget, theme and catalog files, and the convert tool |
| `hardpoint.exe` | The app alone, on its built-in copy of the shipped files |
| `games.spyincognito.hardpoint.fleet.streamDeckPlugin` | The optional Stream Deck plugin |
| `SHA256SUMS` | The SHA-256 hash of the other three files |

To verify:

1. Download `hardpoint-windows.zip` and `SHA256SUMS` from the same release.
2. In PowerShell, in the download folder:

   ```powershell
   Get-FileHash .\hardpoint-windows.zip -Algorithm SHA256
   ```

3. Compare the hash with the `hardpoint-windows.zip` line in `SHA256SUMS` (letter case does not
   matter). If they differ, do not run the file.
4. Optional: the workflow attests build provenance for all three files. With the GitHub CLI:

   ```sh
   gh attestation verify hardpoint-windows.zip --repo SpyIncognito/cic-hardpoint
   ```

   This shows the file was built by the repository's release workflow.

**Which commit an exe is built from.** Each release's tag points at the commit its exe is built
from, and the release notes name it. The app shows the same commit under **Edit**, **Settings**,
**All tabs**, **This build**. Commits after the tag that change only the docs (README, CHANGELOG,
`docs/`) are not built and need no new exe. A change to anything else comes in a new release. The
wiki is a separate repository and never needs a build.

To trust nothing but the source, [build it yourself](#build-from-source): a source build lets you
review the code and run your own exe.

### Build from source

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo deny check
cargo xwin build --release --target x86_64-pc-windows-msvc -p sc-app
```

The Windows release exe is `target/x86_64-pc-windows-msvc/release/hardpoint.exe`. For a release to
hand out, build it with `tools/build-release.sh`: the same build, with the build machine's paths
remapped so they do not end up in the exe; it prints the exe's size and SHA-256.
`tools/check-identity.sh` checks the files and history for personal or internal details before a
push.

#### Contract and dashboard UI tests

They run against the built binary, over the wire only:

```sh
cargo build
cargo build -p sc-service --examples   # the test fleet relay the dashboard UI tests join
cd crates/sc-service/contract && npm ci
node --test contract.test.mjs
SC_PLAYWRIGHT=<dir with node_modules/playwright> node --test dash-ui.test.mjs
```

### Tech stack and layout

- **Rust** workspace, no unsafe code (`unsafe_code = "forbid"`) outside the Win32 calls of the
  contract capture (`crates/sc-capture/src/win/win32.rs`). gRPC client for the game's
  telemetry service; HTTP and WebSocket on `127.0.0.1` for the dashboard pages and the local bus.
- **Native Windows** app: the dashboard in a native window, detached tabs, bezel buttons and a
  tray icon. Elsewhere it runs headless, for testing.
- **Fleet:** the `fleet-proto` wire protocol over TLS with ed25519 identity keys, shared with the
  CIC relay. **Companion:** TLS with SPAKE2 pairing on an 8-digit code.
- **Stream Deck plugin:** TypeScript, bundled with esbuild.

| Path | What |
|---|---|
| `crates/` | The Rust crates ([index](crates/README.md)) |
| `crates/fleet-proto` | The fleet wire protocol shared with the CIC relay: hello, identity challenge, invite, join, card schema, consent, subscriptions, roll-ups, roles and event structure. Tagged `fleet-proto/v<version>`; the relay pins a tag |
| `crates/sc-game` | The game's telemetry service: gRPC client, link with reconnect, replay and scrub |
| `crates/sc-core` | State model, values, catalog, engine and sequences |
| `crates/sc-cargo` | Cargo: box sizes, ship grids and the support rule, auto-place, the place list and matcher, the contract parser, the ledger and the route |
| `crates/sc-service` | The local bus, the portal and dashboard pages over HTTP and WebSocket, and the fleet client (`hardpoint-service` binary) |
| `crates/sc-app` | The Windows desktop app (`hardpoint` binary, `hardpoint.exe` on Windows) |
| `pages/` | The dashboard and portal pages and their vendored libraries, embedded at build time |
| `data/` | Shipped data: cargo grids and boxes, and the place list (`data/places/`), each file with its source |
| `schema/` | The telemetry schema, the single source for every client |
| `streamdeck/` | Hardpoint Fleet Status, a read-only Stream Deck plugin for fleet status keys ([README](streamdeck/README.md)) |
| `tools/` | Release build and identity check scripts, and `fleet-sim` (demo fleet members for testing a CIC relay; not shipped) ([README](tools/README.md)) |
| `Dockerfile` | The `fleet-sim` container image (Hardpoint itself ships as a Windows exe, not an image) |
| `PROTOCOL.md` | The bus, portal, dashboard, fleet and relay protocols, with the changelog |
| `docs/wiki/` | The user guide |
| `docs/screenshots/` | Screenshots for the READMEs and the guide, taken on made-up telemetry and demo fleets |

New in 0.4.2:

| Path | What |
|---|---|
| `crates/sc-cargo` | Cargo grids, boxes and auto-place, places, the contract parser, the ledger and the route |
| `crates/sc-capture` | The contract page reader: one picture of the game window, read on Windows |
| `crates/sc-service/src/contracts` | The contract inputs: the game log reader with its allowlist, capture and pasted text |
| `pages/tabs/` | The Cargo and Map tabs, and the contract board |
| `pages/format3/` | Every built-in widget as JSON files in widget format 3: `themes.json`, `actions.json`, `types.json` and `widgets/`. They ship in the `shipped` folder beside the exe |
| `pages/retire/` | How dashboards saved by older versions open as the new widgets and types |
| `tools/convert-format3.py` | Converts older widget, theme and sequence files to format 3 (Python 3). It ships beside the exe |
| `docs/widget-format-v3.md` | The widget file format |
| `data/` | Cargo grids, box sizes and places |

#### Settings

Settings live in `%APPDATA%\Hardpoint` on Windows (`$XDG_CONFIG_HOME/hardpoint` on Linux). On the
first start, the folder earlier builds used (`sc-key-emulator`) is copied there once and left as a
backup. The bus file stays at `%APPDATA%\sc-key-emulator\bus.json`, where the Stream Deck plugin
looks for it. The files are listed in
[Install and set up](docs/wiki/Install-and-setup.md#settings-folder).

## For AI installers

A scriptable path. Facts for parsing are in [For AI agents](docs/wiki/For-AI-agents.md).

1. **Get the exe.** Either download `hardpoint.exe` and `SHA256SUMS` from the latest release at
   `https://github.com/SpyIncognito/cic-hardpoint/releases`, or build it:
   `cargo xwin build --release --target x86_64-pc-windows-msvc -p sc-app` (output
   `target/x86_64-pc-windows-msvc/release/hardpoint.exe`).
2. **Verify.** `(Get-FileHash .\hardpoint.exe -Algorithm SHA256).Hash` must equal the
   `hardpoint.exe` line in `SHA256SUMS`, case-insensitively. Optionally
   `gh attestation verify hardpoint.exe --repo SpyIncognito/cic-hardpoint`. Stop on a mismatch.
3. **Game prerequisite.** Star Citizen 5.0 LIVE with telemetry on: **Game Telemetry** (and **Game
   Telemetry Actions**) in the game's options, or `server.game.telemetry.enabled = 1` and
   `server.game.telemetry.trigger.actions.enabled = 1` in `user.cfg` in the game installation
   folder. It is the user's game install: ask before changing it.
4. **Passphrase.** Hardpoint reads `SC_TELEMETRY_PASSPHRASE` from the environment, else its own
   setting (**Settings > Game connection**). Do not read, print or store the passphrase yourself;
   let the user press **Find it for me** or paste it.
5. **Place and run.** Copy it to a folder of the user's choice and start it. Flags:
   `--no-splash`. The exe is unsigned, so the first start may need the user to pass SmartScreen.
6. **Config.** None is required beyond the passphrase. Settings are created in
   `%APPDATA%\Hardpoint`; `app-settings.json` takes `splash`, `relay` and `time`
   ([sc-app](crates/sc-app/README.md)).
7. **Ports.** Game telemetry `127.0.0.1:2942` (outgoing) on the game PC, or the game PC's
   `ip:port` (default port 2942) in a direct connection, which is not encrypted. Peer-to-peer
   hosting listens on TCP 47522 and a companion on TCP 47521; allow those on private networks
   only, and only when the user turns those features on. Joining a CIC event makes outgoing
   connections only.
8. **Health check.** The running service writes the bus file
   `%APPDATA%\sc-key-emulator\bus.json` (`{ port, token, pid, version }`); the dashboard's status
   strip shows "Telemetry live" once the game answers.
9. **Headless service** (testing): `hardpoint-service [--port N] [--game HOST:PORT | --replay FILE.jsonl]`;
   environment `SC_MIP_PORT` (pages port, default 47520), `SC_GAME_ADDRESS`,
   `SC_TELEMETRY_PASSPHRASE`, `SC_CONTROL_BUS_FILE`.

## Licence and disclaimer

Built by Spy Incognito Games with help from Claude, Anthropic's AI assistant.

Copyright 2026 Spy Incognito Games. Licensed under the Apache License, Version 2.0; see
[`LICENSE`](LICENSE). Third-party parts keep their own licences, listed in [`NOTICE`](NOTICE).

Hardpoint is an independent project. It is not made, endorsed or supported by Cloud Imperium
Games. Star Citizen and related names are trademarks of their respective owners.

Hardpoint is provided "as is", without warranties or conditions of any kind, and the authors
accept no liability for any damage arising from its use (Apache 2.0, sections 7 and 8). You
install and run it at your own risk. As with any public repository, review the code and verify
the release before you run it.
