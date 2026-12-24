# Troubleshooting

Start with what Hardpoint says: most messages name the cause, and a refusal adds what to do.

## Install and start

**Windows SmartScreen warns about hardpoint.exe.** The exe is not code-signed yet. Check its
SHA-256 against `SHA256SUMS` from the release ([Install and set up](Install-and-setup.md#download-and-check)),
then choose **More info** and **Run anyway**.

**Starting Hardpoint again does nothing new.** Only one Hardpoint runs at a time; a second start
of the same build brings the running one's dashboard to the front. If you closed the window,
Hardpoint is still in the tray: use **Open dashboard** there.

**Starting a new version asks to close the running one.** Another build is in the tray. Choose
**Yes** to close it and start the new one, or **No** to show the running one. See [First
run](Install-and-setup.md#first-run).

**The status strip says Waiting for the game.** Hardpoint has not heard from the game's telemetry
service yet. Start the game (or wait for it to finish loading), and check telemetry is switched
on: **Game Telemetry** in the game's options, or `server.game.telemetry.enabled = 1` in
`user.cfg` ([Turn on the game's telemetry](Install-and-setup.md#turn-on-the-games-telemetry)).
On the game PC, Hardpoint looks for the game on `127.0.0.1:2942`. Click the status to open
**Settings > Game connection**. It then says "The game is not answering at 127.0.0.1:2942. Is Star Citizen running, with Game
Telemetry set to Yes in Options > Comms, FOIP, VR & Head Tracking?"

**Settings says "The game refused the passphrase, or none is set."** The game refused the
passphrase: it is wrong, or the game made a new one. Open **Settings > Game
connection** and press **Find it for me**, or copy the passphrase again from the game's
**Options > Comms, FOIP, VR & Head Tracking**, **Game Telemetry Passphrase**, and paste it. If
`SC_TELEMETRY_PASSPHRASE` is set, Hardpoint uses it first: update or clear it too
([The game's passphrase](Install-and-setup.md#the-games-passphrase)).

**Find it for me says "Not found".** Hardpoint looked in the install folder in use. **Settings >
Game connection** shows that folder and where it came from. If it is not where your game is, for
example on another drive, start the game and press **Find it for me** again, or type the folder
that holds `LIVE` in **Game install folder**
([The install folder](Install-and-setup.md#the-install-folder)). Or paste the passphrase from
the game's options.

**Action buttons do nothing.** Check that actions are on in the game: **Game Telemetry Actions**
in the game's options, or `server.game.telemetry.trigger.actions.enabled = 1` in `user.cfg`.
Then restart the game.

### Direct connection refused

You set Hardpoint on another PC to connect to the game at the game PC's `ip:port`, and the game
refuses. **Settings > Game connection** says "The game at {address} did not take the
connection. It may only be accepting connections from its own PC", and offers companion mode.

- Check that `grpc.client.server.external = 1` is in `user.cfg` on the game PC, then restart
  the game. In our test, changing **Local Services Access** in the game's menu while the game
  was running did not take effect.
- Check the address and port (2942 unless you changed it), and the passphrase.
- Check that the game PC's firewall allows the game on private networks. On our test PC,
  Windows already had rules for the game, so we have not seen whether it asks.
- If it still refuses, use [companion mode](Companion.md): Hardpoint on the game PC is the host,
  and this PC shows and changes things through it. This way works regardless.

Remember the game's warning: the direct connection is not encrypted. Use External only on a
network you trust.

**Widgets are dimmed with NOT ON SHIP or N/A.** Your ship does not report that function. Hover
for the reason. This is expected; see [Dashboards](Dashboards.md#ship-aware-dashboards). If a
ship was learned wrong, use **Reset for every ship** under **Functions a ship lacks**.

**A control is greyed while I am on foot.** Its action, or the data it shows, is set to work only
in a ship's seat (`"inSeat": true` in `actions.json`). On foot it does not press and does not
show its status, and it says why: "only in a ship's seat". Sit in the ship. In a tile with several
controls, only the seat-only ones grey. To change it, set `"inSeat": false` on that action in your
own `actions.json` ([Making widgets](Making-widgets.md#the-inseat-key)).

## Dashboards

**My dashboard is gone after going back to 0.1.1.** 0.1.1 cannot read the dashboards file that
0.4.2 saves. Put the dated copy Hardpoint kept, named with its file version, such as
`dashboards.json.v2-2026-12-22.bak`, back as `dashboards.json`, or import an export you made in
0.1.1. See [Import and export](Dashboards.md#import-and-export).

**The dashboard says the file is from a newer version.** A newer Hardpoint wrote it. This build
does not read or write it; your changes stay in memory only until you update Hardpoint.

**A widget says BROKEN.** The file it is drawn from did not load, failed its checks, or is gone.
Only its own tile is affected, and it keeps its place and settings. The tile gives the file and
the reason; the **Load report** in the add list gives the same line. Fix the file and press
**Reload files**. See [Making widgets](Making-widgets.md#when-a-file-is-wrong).

**A widget says LAST GOOD or BUILT-IN COPY.** One of Hardpoint's shipped files beside
`hardpoint.exe` is broken, so the widget runs on the version that last loaded, or on the copy
built into Hardpoint. It still works. Hover for the file and the reason. Fix or remove the file
and press **Reload files**.

**A widget says STOPPED: DRAW ERROR or TOO SLOW.** Its drawing failed, or took too long. The tooltip gives the error. Fix the file and press **Reload files**.

**My own widget is not in the add list.** Open the **Load report**: a refused file is listed with
the place and the reason. A file of yours may not use one of Hardpoint's ids ("is built in; give
yours its own name"). Widget files go in the `widgets` folder of your settings folder, as
`widgets\<name>.json`, with `"format": 3`.

**The load report says a file is format 1 or 2.** Hardpoint 0.4.2 reads widget format 3
only, so the file is not read. Convert it with Python 3 and the script that ships beside
`hardpoint.exe`, then press **Reload files**. The steps are in [Making
widgets](Making-widgets.md#old-files). The script moves the old file to `format2-old\`. The
same goes for a catalog file from a test build before 0.4.2: "is a format 1 catalog file, which
this Hardpoint does not read".

**The load report says an action "is not in actions.json; it is sent as written".** A widget names
an action Hardpoint does not list, for example one with a typing slip. It still loads and is
sent, and the game decides: if the game does not know it, the press does nothing or the game
refuses it. The note gives the closest listed action as a hint ("did you mean ...?"). Fix the name
in the widget's file, or, for a new game action, add its entry to your own `actions.json`. The
debug log shows what was sent and the game's reply ([below](#the-debug-log)).

**A sequence is left out.** A sequence widget has a step Hardpoint will not run, so it is left out
until the file is fixed. The load report names the widget and the step. A step is refused when its
action is set to hold (a sequence never holds), when it is another sequence, or when it is not an
action id, `{"set": ...}`, `{"next": ...}` or `{"pause": seconds}`. Fix the file, then press
**Reload files**. A sequence you saved in 0.1.1 with such a step is named in a notice when the
dashboard opens.

**I cannot find a widget I used before.** Each thing in the game is one entry now, with its types
inside it. Search for the thing, such as "landing gear", or for an old name or action: the search
finds the widget that took it. Then pick the type.

**The theme editor and the Sequences page are gone.** Themes and sequences are JSON files now.
Your themes and sequences from 0.1.1 still work. To change one, convert it and edit the file
([Making widgets](Making-widgets.md#old-files)).

**The dashboard froze after I added a widget.** Choose **Open dashboard without file widgets** in
the tray menu. It opens the dashboard with every widget drawn from a file off, even when the page
is frozen. In 0.4.2 that is nearly every widget. Fix the file, then open the dashboard again.

**A detached tab does not open on its display.** That display is not connected, or it has no name
(only displays with a name can be remembered), or two displays share a name. Detach again and
choose the display.

**A widget does nothing when pressed, or shows nothing.** Turn on the debug log, press the widget
again, and read the last lines ([below](#the-debug-log)).

**An import left things out.** The summary lists each item and why: an unknown widget, a theme
this Hardpoint does not have, a bad bezel mapping and so on. The rest is kept.

**The port light says LOCKED, but a port is open.** The light shows only the last lock or unlock
the game accepted, from any window or the Stream Deck. The game does not report port lock state, so
a port opened in the game does not show. Press **LOCK** again.

**An ATC button said REQUEST SENT, but nothing happened.** The button shows only that the game
took the press. The game does not report ATC's answer. Check the game's own screen.

**VTOL does not change.** The game changes VTOL mode only while the thrusters are powered on.
Turn on thruster power, then press again. The [debug log](#the-debug-log) shows the command was
sent and accepted, so the press reached the game.

## Cargo, contracts and map

**A contract I accepted is not in the list.** Check that **Read contract lines from the game log**
is on, under the gear (**Sources**) on the Cargo tab. With it off, use **Capture contract page**,
your own snip or pasted text instead. See [Cargo](Cargo.md). The log reader runs only on the PC
with the game, not in a direct connection from another PC.

The gear also names the `Game.log` it reads. If it says "No game log found in <folder>: set the
install folder under Settings > Game connection.", Hardpoint is looking in the wrong folder. Type
the folder that holds `LIVE` in **Game install folder**, or start the game so Hardpoint finds it
([The install folder](Install-and-setup.md#the-install-folder)).

**A contract shows "1 of 2 deliveries known".** The game sent only part of the contract. Add the
rest: press **+ Add item** on the card, or capture or paste the contract page. See
[Cargo](Cargo.md#a-contract-known-in-part).

**Capture reads nothing.** Hardpoint says why, and offers pasting instead:

| Hardpoint says | What to do |
|---|---|
| "The game is minimised. Restore it (behind other windows is fine) with the contract page open, or paste the text." | Restore the game window; it may stay behind other windows |
| "No Star Citizen window titled "Star Citizen" was found. Is the game running? Paste the contract text instead, or check the game window title under the Cargo tab's gear (Sources)." | Start the game, or paste the text. If your game window has another title, set **Game window title** under the gear (Sources); leave it empty for the default, "Star Citizen" |
| "The picture of the game came back empty. Set the game to borderless windowed to capture, or paste the text." | Switch the game to borderless windowed |
| "No contract page was found in the picture. Open the contract in mobiGlas with PRIMARY OBJECTIVES showing, or paste the text." | Open the contract in your mobiGlas |
| "Windows has no English text recognition. Add English (United States) in Settings > Time & language > Language & region, or paste the text." | Add English (United States) in Windows |
| "Screenshot capture is off in Sources." | Turn on **Screenshot capture** under the gear, or paste the text |

[OWNER-TEST: contract-page capture in each display mode: windowed, borderless windowed and
fullscreen (also display scaling of 125% or more, and HDR).]

**Share to CIC is greyed.** It says why under the button:

| It says | What to do |
|---|---|
| "Needs a CIC server" | The contract board is for CIC events only. Join a CIC event |
| "This CIC can't show contracts yet" | The event's CIC relay has no contract board. Ask its operator to update to CIC 0.3.1 or later |
| "At most 8 contracts can be shared at once: stop sharing one first." | Press **Stop sharing** on one of your shared contracts |

**My shared contract says "Changed since shared".** You edited it after sharing. Press **Update
CIC** to send it as it is now. Loaded and delivered marks go without it.

**My ask says "Busy, try later".** The owner has too many asks open, you asked too often, or the
owner's connection dropped. Ask again later. See [Fleet with CIC](Fleet-CIC.md#ask-to-share).

**My crew do not see my ship's cargo.** Check that they are in your session or event and that
you picked them as crew. If the crew picker says "This CIC relay needs an update for ship sharing; a peer-to-peer session works now", the CIC relay does not offer crew sharing (it needs CIC 0.3.1 or later): use a peer-to-peer session
instead, or ask the relay's operator to update. If it says
"Their Hardpoint needs an update for ship sharing", that player needs 0.4.2. See
[Ship crew](Ship-crew.md).

## The debug log

The debug log is a text file of what your widgets send and read. Use it to find out why a widget
does nothing, or shows nothing.

**Turn it on.** Press **Edit**, then **Settings**, then **All tabs**. Under **Debug**, tick **Debug
logging**. It is off by default, and stays as you set it. Untick it when you are done. It is set
on the game PC: a companion cannot turn it on.

![Settings, All tabs, Debug: the Debug logging checkbox, off, and its note on where the file is kept](../screenshots/settings-debug.png)

**Where it is.** `hardpoint-debug.log` in your settings folder:
`%APPDATA%\Hardpoint\hardpoint-debug.log` on Windows. When it reaches 2 MiB it is renamed
`hardpoint-debug.log.1` and a new one starts, so there is one older copy at most. It stays on your
PC: it is never sent to a fleet, a relay or a companion.

**What it holds.** One line per event: the time, what happened, the widget (with its type, control
and state), then the detail.

| Line | What it says |
|---|---|
| `press` | A page triggered an action: what it names |
| `sent` | The action Hardpoint sent to the game |
| `reply` | The game's answer: `ok`, or its refusal |
| `refused` | Hardpoint did not send it, and why: not seated, or the hold let go early |
| `read` | A widget read a value: the telemetry path and the value, or `nothing` |

A `sent` line names the action exactly as written, so an action the game does not know shows
there with the game's reply. A `read` that says `nothing` while you are in a ship points at the
path in the data entry. The log holds only these lines: never your passphrase or keys.

**Attach it to a bug report.** Turn it on, do the thing that goes wrong, then attach
`hardpoint-debug.log` to your report ([below](#reporting-a-bug)).

## Fleet: general

**The panel says Fleet offline, trying again in N s.** The connection dropped. Hardpoint
reconnects by itself (1 s, doubling to 30 s). If it keeps failing, check your network, then ask
whoever runs the server or hosts the fleet.

**Everyone shows OFFLINE.** A card that has not been updated for 10 s shows OFFLINE. If it is
everyone, your own connection is probably down: see the line under the panel's header.

**"fleet protocol N is not supported: this side needs protocol 2.x".** Hardpoint and the server
speak different major versions of the fleet protocol. Update Hardpoint, or ask the server's
operator (or the host) to update theirs.

**"Sharing off" in the header.** You send no fields yet. Press **What I send** and turn on what you
want to share.

### CIC refusals

| Hardpoint says | Why | What to do |
|---|---|---|
| ...then "Make a new connection code in the CIC portal" | The code was used already, is past its 12 hours, is not known, or this Hardpoint is not linked to an account yet | On the portal's **Account** page press **Make a connection code** and paste the new one |
| ...then "The account is disabled: ask a CIC admin" | Your account was revoked | Ask a CIC admin |
| Kicked | You were kicked from the event | Talk to the event's admiral |
| The event is not offered, or it is another event | You chose an event that is not in the list, or the code was made for another event | Paste the code again and choose from the list |

You made a new connection code on another PC? A new code links that PC and drops the old one.
Each account has one Hardpoint at a time.

### Peer-to-peer refusals

| Hardpoint adds | Why | What to do |
|---|---|---|
| "Ask the host for the current invite" | A wrong or old code, or too many wrong codes from your address | Ask the host for the invite they show now |
| "The host banned this fleet key: only the host can lift it" | The host kicked you | Only the host can lift it |
| "The fleet is full: ask the host to make room" | The fleet has 64 members | Ask the host |
| "The host's session ended: ask the host for a new invite once they host again" | The host restarted Hardpoint or stopped hosting | Get a new invite once they host again |

Removed by the host (not kicked)? Join again with the current invite.

### Hosting

**Friends on your network cannot join.** Check that Windows allowed Hardpoint on private
networks when you started hosting (see [Firewall](#firewall)), and that your network is set as
private in Windows.

**Friends outside your network cannot join.** Forward TCP port 47522 (or your port) on your
router to the hosting PC, type your public address or DNS name in the Hosting panel, press
**Use this address**, and send them the public invite. Hardpoint does not open router ports for
you. Or use a VPN.

**The Host button is missing.** Hosting runs on the game PC itself; a companion's page does not
offer it.

## Companion

| Message | Why | What to do |
|---|---|---|
| "this game PC runs Hardpoint A and the companion B; update both to the same version" | The two machines run different Hardpoint versions | Install the same release on both |
| "pairing failed: check the code" | A wrong code (it does not say which side typed it wrong) | Check the address and the 8 digits, and try again |
| "pairing stopped after 3 wrong codes" | Three wrong codes | Press **New code** on the companion |
| "the companion is not showing a pairing code" | The code expired (2 minutes) or was never shown | Press **Show pairing code** on the companion |
| "too many pairing attempts; wait 5 s" | One try per address every 5 s | Wait, then try again |
| "pairing was cancelled on the companion" | **Cancel** was pressed on the companion, or the code ran out | Start again |
| "not paired at <address>" | Another machine answers at that address now | Check the address, or pair again |

**The game PC keeps saying connecting to <name>.** The laptop is asleep, off the network, or not
in **Be a companion** mode, or its firewall blocks TCP 47521. Wake it and check the mode.

**Buttons on the companion answer "stale".** The action arrived more than 1 s after you pressed
it: the network between the two is slow. Try a wired connection or a closer Wi-Fi access point.

## Stream Deck

**Keys read HARDPOINT OFF.** Hardpoint is not running on this PC, or the plugin cannot find
`%APPDATA%\sc-key-emulator\bus.json`. Start Hardpoint; the plugin tries again every 2 s. Do not
delete the `sc-key-emulator` folder.

**Keys read NO FLEET.** Join a fleet in Hardpoint. On a companion the keys always read NO FLEET:
install the plugin on the PC that holds the fleet (the game PC in companion mode).

**A key reads NO ACCESS.** Your role does not cover that scope or member. Pick another in the
key's settings.

## Firewall

Windows asks only when Hardpoint listens for other machines: when you host (TCP 47522) and when
a laptop is a companion (TCP 47521). Allow private networks only. To fix a wrong choice, open
**Windows Security**, **Firewall & network protection**, **Allow an app through firewall**, and
change the entry for Hardpoint.

## Do I need a hard refresh?

No. Hardpoint's pages come from the app itself, fresh every time, so there is no cached copy to
clear after an update. On the CIC side, each update gets new asset addresses, and the CIC Live
page offers **Reload** when the server runs a newer build.

**The Fleet tab shows an error with Reload.** Something stopped the board. Press **Reload**. If
it comes back, note the message for a bug report.

## Reporting a bug

Say what you did, what you expected and what Hardpoint said, and which build you run (**Edit**, then
**Settings**, **All tabs**, **This build**). A telemetry recording (tray:
**Record telemetry**) helps with dashboard problems; recordings are scrubbed of your aUEC balance
and ship, seat and weapon names. For a widget that does not work, attach the [debug
log](#the-debug-log). Never put your game passphrase in a report.

Check [Known issues](Known-issues.md) first: it may be there already.
