# Install and set up

Hardpoint is one program, `hardpoint.exe`: a Windows exe that runs a Rust application. There is
no installer: download it, check it, and run it.

**Heads-up: the exe is not code-signed.** Windows SmartScreen may warn the first time you run it
(see [First run](#first-run)). With no signature to vouch for the file, the hash check below is
how you know the exe you run is the one the release built. Do it before the first run of each
new version.

## What you need

- A Windows PC that runs Star Citizen 5.0 LIVE.
- The game's telemetry service, switched on (below). It is an official feature of the game. On
  the game PC it answers on `127.0.0.1:2942`. Hardpoint only reads from it and calls it; it
  changes no game files.
- The game's telemetry passphrase (below).
- For a laptop or second PC: either a [direct connection](#two-ways-to-connect) to the game, or
  [companion mode](Companion.md).

## Turn on the game's telemetry

The telemetry service is off by default. Either the game's options or `user.cfg` turns it on.

**In the game:** open **Options > Comms, FOIP, VR & Head Tracking** and turn on:

- **Game Telemetry**, so the game sends its data.
- **Game Telemetry Actions**, so Hardpoint's buttons, toggles and sequences reach the game.

**Or in `user.cfg`:** add these lines to `user.cfg` in the game installation folder. If there is
no `user.cfg`, create it.

```text
server.game.telemetry.enabled = 1
server.game.telemetry.trigger.actions.enabled = 1
```

The second line lets actions reach the game. Without it, dashboards, lamps and readouts work, but
buttons, toggles and sequences do nothing. Then start (or restart) the game.

[OWNER-TEST: which switch is needed: the in-game Game Telemetry toggle, the `user.cfg` line, or
both. Until then, both are given as either-or, as CIG's SDK doc says.]

Widgets for something the game does not send stay empty. 0.4.2 adds readouts for 5.0: location,
quantum travel, operator mode, game state, the tracked contract, FPS and ping, and your CrimeStat
(shown to you only, never on a card). The game's 191 actions are built in; push-to-talk is never
offered.

**Check it is on:** Hardpoint's status strip shows **Telemetry live**.

## The game's passphrase

The game protects its telemetry service with a passphrase. If the passphrase is empty, the game
makes one and saves it in your game profile, as the attribute `GameTelemetryPassphrase` in:

```text
<install folder>\<channel>\USER\Client\<n>\Profiles\default\attributes.xml
```

The channel is `LIVE`. You can also see and copy the passphrase in the game under **Options >
Comms, FOIP, VR & Head Tracking**, **Game Telemetry Passphrase**.

### The install folder

The install folder is the one that holds `LIVE`. Hardpoint finds it in this order:

1. a folder you typed in **Game install folder** always wins;
2. else the folder of the running game (`StarCitizen.exe`);
3. else the folder it found when the game last ran;
4. else the default, `C:\Program Files\Roberts Space Industries\StarCitizen`.

So if your game is on another drive, run the game while Hardpoint is open. Hardpoint finds the
folder and remembers it for when the game is not running. Hardpoint does not read the RSI
Launcher's settings.

**Settings > Game connection** shows the folder in use and where it came from: "set by you",
"found from the running game", "found from the game when it last ran" or "the default folder".
The Cargo tab's gear (**Sources**) shows the same folder while the game-log switch is on. Clear
**Game install folder** to let Hardpoint find it again.

Give the passphrase to Hardpoint in one of these ways:

1. **Find it for me.** In Hardpoint, open **Settings > Game connection** and press **Find it for
   me**. Hardpoint reads the passphrase from your game profile in the folder in use, only when
   you press the button, and says "Found in the LIVE game profile and saved." If it is not found,
   Hardpoint says so and tells you to paste it. If it found no install folder, it also asks you
   to set **Game install folder** to where Star Citizen is installed (the folder that holds LIVE).
2. **Paste it.** Copy it from the game's options and paste it under **Settings > Game
   connection**.
3. **Environment variable.** Set `SC_TELEMETRY_PASSPHRASE`. If it is set, Hardpoint uses it
   first, before its own setting.

Hardpoint keeps the passphrase on that PC, in `app-settings.json` in the [settings
folder](#settings-folder). It is never logged, shown or sent anywhere except to the game.
Settings shows only where it comes from: "from SC_TELEMETRY_PASSPHRASE", "from this setting" or
"not set".

If the passphrase is wrong, or the game made a new one, **Settings > Game connection** says:
"The game refused the passphrase, or none is set. Copy the Game Telemetry Passphrase from the
game and paste it here, or press Find it for me." Press **Find it for me** again, or paste the
new one. After several wrong tries the game refuses calls for a moment; Hardpoint waits and tries
again.

## Two ways to connect

Hardpoint can run on the game PC, or on another PC such as a laptop. For another PC there are two
ways.

### 1. Direct

Hardpoint on the other PC connects to the game at the game PC's `ip:port`, with the passphrase.
It needs one line in `user.cfg` on the game PC before the game starts.

**The game's warning:** this connection is not encrypted. Anyone on the network path can read the
passphrase and, with actions on, send actions to your game. Use External only on a network you
trust, such as your home network.

1. On the game PC, before you launch the game, add this line to `user.cfg`:

   ```text
   grpc.client.server.external = 1
   ```

   This is the game's **Local Services Access** option, set to **External**: 0 (the default)
   means the game PC only, 1 means all network interfaces. The game reads it when it starts. In
   our test on 5.0 LIVE, the line in `user.cfg` worked, and changing the option in the game's
   menu while the game was running did not take effect. Whether the menu option alone works after
   a restart is not tested, so use the `user.cfg` line. The game's port is 2942 unless you
   changed it.
2. Start the game, and turn on telemetry and the passphrase as above.
3. On the other PC, start Hardpoint, open **Settings > Game connection**, and type the game PC's
   address and port in **Game address**, such as `192.0.2.10:2942`. Paste the passphrase under
   **Passphrase** and press **Save passphrase**. **Find it for me** reads the game profile on the
   PC it runs on, so on another PC paste the passphrase instead. The game's warning shows beside
   the address.
4. The status strip shows **Telemetry live** once the game answers.

If the game refuses the connection, Settings says:

> The game at {address} did not take the connection. It may only be accepting connections from
> its own PC: add the line grpc.client.server.external = 1 to the game's user.cfg, then restart
> the game (changing Local Services Access in the game's menu while it runs does not take
> effect). Or use companion mode: run Hardpoint on the game PC in Relay mode and pair this one
> as its companion.

See [Troubleshooting](Troubleshooting.md#direct-connection-refused).

The game-log reader and contract-page capture read the game PC's own log and window, so they do
not work in a direct connection from another PC. Use companion mode if you want them.

### 2. Companion

Hardpoint on the game PC is the host: it reads the game and does the work. Hardpoint on the
other PC shows its dashboards and fleet panel and sends your changes back. This way works
regardless of the game's External option. See [Companion](Companion.md). Its link is encrypted, so it avoids the warning above.

## Download and check

Releases are at
[github.com/SpyIncognito/cic-hardpoint/releases](https://github.com/SpyIncognito/cic-hardpoint/releases).
Each one is built from a version tag by the repository's release workflow on a GitHub-hosted
Windows runner, and holds four files:

| File | What |
|---|---|
| `hardpoint-windows.zip` | The app, `hardpoint.exe`, with the `shipped` folder of widget, catalog and theme files beside it |
| `hardpoint.exe` | The app alone. It runs on its own built-in copy of the shipped files |
| `games.spyincognito.hardpoint.fleet.streamDeckPlugin` | The optional Stream Deck plugin ([Stream Deck](Stream-Deck.md)) |
| `SHA256SUMS` | The SHA-256 hash of the other three files |

1. Download `hardpoint-windows.zip` and `SHA256SUMS` from the latest release.
2. Check the file. In PowerShell, in the download folder:

   ```powershell
   Get-FileHash .\hardpoint-windows.zip -Algorithm SHA256
   ```

   The hash must match the line for `hardpoint-windows.zip` in `SHA256SUMS` (letter case does not
   matter). If it does not, delete the file and do not run it.
3. Optional: each release also has a build provenance attestation, which shows the file was
   built by the repository's release workflow. With the GitHub CLI:
   `gh attestation verify hardpoint-windows.zip --repo SpyIncognito/cic-hardpoint`.
4. Unzip it wherever you keep programs, for example a `Hardpoint` folder in your user folder.
   Keep the `shipped` folder beside `hardpoint.exe`: it holds the widget files you can read and
   copy, and the script that converts old files ([Making widgets](Making-widgets.md#two-folders)).

### Or build it yourself

A source build lets you review the code and run an exe you built. The build commands are in the
repository README, under [Build from source](../../README.md#build-from-source).

## First run

1. Double-click `hardpoint.exe`.
2. The exe is not code-signed yet, so Windows SmartScreen may show "Windows protected your PC"
   the first time. Choose **More info**, check that the name is `hardpoint.exe`, then **Run anyway**.
3. A short splash shows while Hardpoint starts, then the dashboard window opens. A new install
   starts with the default layout: the **Generic** dashboard, with the **Ship** and **FPS** tabs
   ([Dashboards](Dashboards.md#the-default-layout)). Dashboards you already have are kept.
4. Give Hardpoint the game's passphrase ([above](#the-games-passphrase)).
5. Hardpoint also puts an icon in the tray. Closing the window leaves it running there; use the
   tray icon's menu to open the dashboard again or to quit. The first time you close the window,
   Hardpoint says so: it keeps running in the tray, so the Stream Deck, detached tabs and
   recording keep working. Click the icon to open the dashboard again; right-click it and choose
   **Quit** to quit.

Only one Hardpoint runs at a time. Starting the same build again brings the running one's
dashboard to the front. Starting a different build, such as a new version, while one runs in the
tray asks first: "Close the running one and start this one? No shows the running one instead."
**Yes** asks the running one to close (a recording it is making stops) and starts the new one.
Hardpoint 0.1.1 cannot be asked to close, so it is ended.

### Which build you run

Press **Edit**, then **Settings**, then **All tabs**. Near the end, **This build** says which
Hardpoint runs: "Hardpoint <version>." then "Build <commit>, made <time>." Give these in a bug
report. The window title is the app's name alone.

**Licences**, below it, lists the third-party parts Hardpoint includes and their licences, as the
`NOTICE` file does.

![Settings, All tabs: This build reads "Hardpoint 0.4.2." and the build, above Licences](../screenshots/settings-this-build.png)

### Is it reading the game?

The status strip at the top of the dashboard tells you:

| It says | Meaning |
|---|---|
| Telemetry live | The game is sending data |
| Waiting for the game | Hardpoint is running, the game's telemetry service has not answered yet |
| Telemetry off | The telemetry link is idle |
| Service not running | The dashboard cannot reach Hardpoint's own service |

While it says **Waiting for the game** or **Telemetry off**, click it to open **Settings > Game
connection**.

If the game does not take the connection, **Settings > Game connection** says why, in plain
words:

| Settings says | Meaning |
|---|---|
| "The game is not answering at {address}. Is Star Citizen running, with Game Telemetry set to Yes in Options > Comms, FOIP, VR & Head Tracking?" | The game is not running, or its telemetry is off |
| "The game has no passphrase yet: set Game Telemetry to No and then Yes in the game, and copy its Game Telemetry Passphrase." | The game has not made a passphrase yet |
| "The game refused the passphrase, or none is set. Copy the Game Telemetry Passphrase from the game and paste it here, or press Find it for me." | The passphrase is wrong, or the game made a new one |
| "The game refused the passphrase in SC_TELEMETRY_PASSPHRASE. Set the variable to the game's Game Telemetry Passphrase and restart Hardpoint." | The same, with the passphrase from the environment variable |
| "The game is refusing calls for a moment after wrong passphrases. Hardpoint waits and tries again." | Too many wrong tries; wait |

Most widgets need you to be in a ship. A widget for something your ship does not report is
dimmed with `NOT ON SHIP` or `N/A` (see [Dashboards](Dashboards.md#ship-aware-dashboards)).

![The status strip with Telemetry live and the ship's name](../screenshots/status-strip.png)

## Game log and screenshot switches

Two switches decide what Hardpoint reads for your contracts. Both are on by default, and
everything works with both off: telemetry plus typing. They are on the [Cargo](Cargo.md) tab,
under the gear (**Sources**), and on the first-run screen of that tab. They are set on the game
PC; a companion cannot change them.

| Switch | What it does |
|---|---|
| **Read contract lines from the game log** | Reads a few named contract lines from the game's log, by field only |
| **Screenshot capture** | Lets one press take one picture of the game window, to read the contract panel |

The game log is read from the [install folder](#the-install-folder) in use. The gear names the
exact `Game.log` it reads for each channel. If there is none, it says: "No game log found in
<folder>: set the install folder under Settings > Game connection." On a direct connection to a
game on another PC, there is no game log or capture on this PC; companion mode on the game PC
reads them.

What each reads, and what is never read: [What Hardpoint reads, and what it never
reads](../../README.md#what-hardpoint-reads-and-what-it-never-reads). How they fill your contract
list: [Cargo](Cargo.md).

## The tray menu

| Item | What it does |
|---|---|
| Open dashboard | Shows the dashboard window |
| Open dashboard without file widgets | Opens the dashboard again with every widget drawn from a file off, even when one has frozen the page ([Dashboards](Dashboards.md#broken-and-last-good-widgets)) |
| Restore detached tabs | Opens each tab you placed on a display, on that display |
| Record telemetry | Records the game's telemetry to a file, for replay or a bug report. Recordings are scrubbed: your aUEC balance and ship, seat and weapon names are taken out. REC shows on the status strip while it runs |
| Open recordings folder | The `recordings` folder in the settings folder |
| Relay items | Only in relay mode; see [Companion](Companion.md) |
| Quit | Stops Hardpoint |

In 0.4.2 a recording also drops any player name. Location and contract readouts stay in a
recording, so look at a recording before you share it.

## Settings folder

Everything Hardpoint keeps is in one folder:

```text
%APPDATA%\Hardpoint
```

Paste that into the Explorer address bar to open it. The main files:

| File | What |
|---|---|
| `dashboards.json` | Your dashboards, tabs and widgets |
| `themes.json` | Optional: your own themes, in widget format 3, or as the 0.1.1 theme editor saved them ([Making widgets](Making-widgets.md#themes)) |
| `themes\` | Optional: your own theme files |
| `app-settings.json` | Splash, time display, relay mode and hosting settings; the game connection (address, passphrase, the install folder you typed and the one last found); the two contract switches; the debug log setting |
| `ship-support.json` | What Hardpoint learned about which functions each ship reports |
| `fleet-identity.key` | Your fleet key (keep it private; it is what fleets know you by) |
| `fleets.json` | Fleets you joined: address, server key and handle, never a code |
| `fleet-consent.json` | What your card sends |
| `fleet-view.json` | Your own groups and card fields in the fleet panel |
| `fleet-layout.json` | Your Fleet tab layouts |
| `fleet-bans.json` | Players you banned while hosting |
| `relay-identity.key`, `relay-peers.json` | Companion pairing |
| `recordings\` | Telemetry recordings |
| `cargo.json` | Your contracts, boxes and grid plans, and event mode |
| `cargo-places.json` | Places Hardpoint learned from telemetry |
| `actions.json` | Optional: actions and values you add, and changes to Hardpoint's, such as a hold or whether a value may be shared ([Making widgets](Making-widgets.md#actions-and-data)) |
| `types.json` | Optional: your own widget types ([Making widgets](Making-widgets.md#types)) |
| `widgets\` | Optional: your own widget files ([Making widgets](Making-widgets.md)) |
| `images\` | Optional: pictures your own types draw |
| `catalog\` | Optional: your own add list headings (`groups.json`). The catalog files of a test build before 0.4.2 (`values.json`, `actions.json`, `states.json`) are not read; the load report names them |
| `sequences.json` | Sequences you saved in 0.1.1. They still run ([Making widgets](Making-widgets.md#old-files)) |
| `format2-old\` | Old files the convert script moved aside ([Making widgets](Making-widgets.md#old-files)) |
| `hardpoint-debug.log`, `hardpoint-debug.log.1` | The debug log, only while it is on ([Troubleshooting](Troubleshooting.md#the-debug-log)) |
| `dashboards.json.v<n>-<date>.bak`, `sequences.json.<date>.bak` | Dated copies of a file as it was: before the first save of dashboards in a newer file version, and before a sequences file is saved without a sequence it could not load. Never written over |

To back up your setup, copy the folder while Hardpoint is closed. To move dashboards only, use
**Export** and **Import** instead (see [Dashboards](Dashboards.md#import-and-export)).
`app-settings.json` holds your game passphrase when you saved it in Hardpoint, and
`fleet-identity.key` is your fleet key, so keep a backup private.

If you used an earlier build that kept its settings in `%APPDATA%\sc-key-emulator`, Hardpoint
copied them to the new folder once, on its first start, and left the old folder as a backup.
The Stream Deck plugin still finds Hardpoint through `%APPDATA%\sc-key-emulator\bus.json`, so
leave that folder in place.

### Turn off the splash

In `app-settings.json`, set `"splash": false`. Or start Hardpoint with `hardpoint.exe --no-splash`.

## Firewall prompts

On the game PC, Hardpoint talks to the game and to its own windows on `127.0.0.1` only, which
needs no firewall rule. Windows asks about the firewall only when Hardpoint starts listening for
other machines:

| When | Why | What to choose |
|---|---|---|
| You start hosting a peer-to-peer fleet | Friends connect to your PC on TCP port 47522 | Allow on **private** networks; leave public unticked |
| You turn on **Be a companion** on a laptop | The game PC connects to it on TCP port 47521 | Allow on **private** networks |

Joining a CIC event or someone else's fleet, relaying from the game PC, and a direct connection
from another PC to the game only make outgoing connections from Hardpoint: no prompt for
Hardpoint. In a direct connection the game itself listens on the network, on TCP 2942.
Whether Windows asks you to allow the game through the firewall is not known yet: on our test
PC, Windows already had rules allowing the game. If Windows asks, allow it on **private**
networks only.

The prompt is a Windows Defender Firewall dialog naming Hardpoint. Tick **Private networks**,
leave **Public networks** unticked, and choose **Allow access**.

If you chose wrong, open **Windows Security**, then **Firewall & network protection**, then
**Allow an app through firewall**, and fix the entry for Hardpoint.

## Next

- [Dashboards](Dashboards.md): make the screen your own.
- [Cargo](Cargo.md) and [Map](Map.md): your cargo grid, contracts and route.
- [Fleet with CIC](Fleet-CIC.md) or [Peer to peer](Fleet-P2P.md): fly with others.
- [Companion](Companion.md): use a laptop or tablet as the screen.
