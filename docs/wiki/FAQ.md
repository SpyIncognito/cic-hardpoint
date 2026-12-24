# FAQ

**Does Hardpoint press keys or touch the game's files?**
No. Hardpoint reads the game's telemetry service, an official feature of Star Citizen 5.0, and
its buttons call that same service. It changes no game files. It also reads a few named contract
lines from the game's log (on by default, with an off switch), and reads your game profile for
the passphrase only when you press **Find it for me**. See [What Hardpoint reads, and what it
never reads](../../README.md#what-hardpoint-reads-and-what-it-never-reads).

**Does Hardpoint take screenshots?**
Only when you press **Capture contract page** on the Cargo tab, with **Screenshot capture** on.
One press takes one picture of the game window; Hardpoint reads only the contract panel and
drops the rest at once. The picture is never saved or sent. A
picture is never taken by itself, and you can turn the switch off.

**Where does Hardpoint get the game's passphrase?**
From the `SC_TELEMETRY_PASSPHRASE` environment variable, or else from its own setting under
**Settings > Game connection**, where **Find it for me** fills it in or you paste it. It is
never logged, shown or sent anywhere except to the game. See [The game's
passphrase](Install-and-setup.md#the-games-passphrase).

**Where did the long widget list go?**
Each thing in the game is one widget now, with its types inside it. Landing gear is one entry,
with a lever, lamps, keys and buttons as its types, in place of a separate lamp, toggle and action
buttons. A new install lists 233 widgets. Search for the thing, or an old name, then pick the
type. See
[Widgets](Dashboards.md#widgets).

**Where are the theme editor and the Sequences page?**
Gone in 0.4.2: themes and sequences are JSON files now, like widgets. Your themes and sequences
from 0.1.1 still work. To change one, see [Old files](Making-widgets.md#old-files).

**Can I change a widget or make my own?**
Yes, in JSON. Press **Duplicate and edit** on a widget for a copy in your widgets folder, change
it in a text editor, and press **Reload files**. No rebuild or restart is needed. See [Making
widgets](Making-widgets.md).

**Does it run on Linux or macOS?**
The app with its windows is for Windows. The fleet server, CIC, runs on Linux.

**Do I need a CIC server to fly with friends?**
No. One of you can host a peer-to-peer fleet from Hardpoint itself; see
[Peer to peer](Fleet-P2P.md). CIC is for orgs that plan events with units and roles ahead of
time.

**What do other players see about me?**
Only the fields you turn on under **What I send**, and only the people your seat or the fleet
allows. Everything is off until you turn it on. Your aUEC balance, keybinds and sequences are
never on a card. Peer to peer, you may also tick other values whose entry in `actions.json` says
`"shareable": true`. As shipped there are none: you mark a value shareable in your own
`actions.json`. A crewmate gets one only if their own `actions.json` defines it. See [What you
share](Fleet-CIC.md#what-you-share) and [Share any value](Fleet-P2P.md#share-any-value).

**Does a peer-to-peer host see my card?**
Yes. The host reads every card that passes through their PC, and every member sees every card.
Each sees only the fields you send. The join screen says so before you join.

**Can I share my ship's cargo with my crew in a CIC event?**
Yes, when the event's CIC relay offers crew sharing. The ship's owner picks a crew from the
event's members, and only the crew get the ship's grid, contracts and route. The relay passes
them end to end encrypted and never reads, stores or logs them. It works in a peer-to-peer
session too. See [Ship crew](Ship-crew.md).

**Do others in a CIC event see my contracts?**
Only a contract you put on the board with **Share to CIC** on the Cargo tab, one at a time. It is
off until you press it, and **Stop sharing** takes it off. Your grid, box layout and route are
never on the board. Hardpoint never shares a contract in the game for you: an ask from another
member only tells you they would like it. See [Cargo](Cargo.md#share-to-cic).

**Does the CIC server store my card?**
No. CIC passes cards on to the members who may see them and keeps them in memory only. It keeps
your account, your events and the event's units and roles.

**What is my fleet key?**
A key Hardpoint makes the first time you use a fleet, kept in `fleet-identity.key` in the
settings folder. A peer-to-peer fleet knows you by it, so a rejoin and a ban follow the key, not
your handle; CIC links it to your account when you connect. Keep the file private. The panel
shows its fingerprint.

**I changed PC. How do I take my setup with me?**
Copy the settings folder, `%APPDATA%\Hardpoint`, while Hardpoint is closed. To move dashboards
only, use **Export** and **Import**. For a CIC event, just make a new connection code on the new
PC.

**Can I use Hardpoint on a laptop next to my game PC?**
Yes, two ways. **Direct:** Hardpoint on the laptop connects to the game at the game PC's
`ip:port` with the passphrase, after you add `grpc.client.server.external = 1` to `user.cfg`
on the game PC and start the game. In our test on 5.0 LIVE, the game served the laptop while
Hardpoint and other telemetry apps on the game PC stayed connected. The game warns that this
connection is not encrypted, so use it only on a network you trust. **Companion:**
Hardpoint on the game PC is the host, and the laptop shows its dashboards and fleet panel; both
run the same Hardpoint version. This way works regardless. See [Two ways to
connect](Install-and-setup.md#two-ways-to-connect) and [Companion](Companion.md).

**Why does my laptop's Stream Deck read NO FLEET?**
A companion has no fleet of its own. Plug the deck into the game PC and install the plugin there.
In a direct connection, the laptop's Hardpoint is a full Hardpoint and holds the fleet, so the
plugin works on the laptop.

**Can I change seats, roles or units from Hardpoint?**
No, that is done in the CIC portal. Use **Open in CIC** in the fleet panel to go to the event's
page.

**How many people can join a peer-to-peer fleet?**
Up to 64, the host included.

**Does Hardpoint set up my router for hosting?**
No. Forward TCP port 47522 (or the port you chose) by hand, or use a VPN.

**How do I turn off the launch splash?**
Set `"splash": false` in `app-settings.json`, or start with `hardpoint.exe --no-splash`.

**Where do I report a problem?**
On the project's issue tracker. See [Troubleshooting](Troubleshooting.md#reporting-a-bug) for
what to include.
