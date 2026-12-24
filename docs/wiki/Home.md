# Hardpoint

Your ship's status on your own screens, and your fleet's status beside it.

Hardpoint is a Windows app for Star Citizen players. Star Citizen 5.0 has a telemetry service, an
official feature of the game; Hardpoint reads it and turns it into dashboards you arrange
yourself, on your main screen, on a second display, or on a laptop or tablet beside you. Shields,
hull, fuel, power, weapons, cautions and your ship's settings sit where you want them, and each
ship can have its own dashboard that comes up when you board.

![A ship dashboard: status strip, ship systems, toggles, readouts and the shield ring](../screenshots/hp-dash.png)

New in 0.4.2: a [Cargo](Cargo.md) tab with a 3D cargo grid for your ship and a
list of your contracts, and a [Map](Map.md) tab with your route. In a peer-to-peer session, or
a CIC event whose relay offers it, a ship's owner can share them with the ship's
[crew](Ship-crew.md). In a CIC event you can also put a contract on the event's contract board
with **Share to CIC**. Every widget is now drawn from JSON files, one entry per thing with its
types to choose from, and you can [fix or make your own](Making-widgets.md) with no rebuild.

![The Cargo tab: the 3D cargo grid of a Drake Golem OX and three contracts, on demo data](../screenshots/cargo-tab.png)

When you fly with others, Hardpoint puts you in the fleet. Join your org's event on a CIC server
with a connection code, or host a small fleet for friends from your own PC with no server to run.
Everyone's status card shows up by fleet, wing and squad, with roll-ups and alerts for who is
down, as your role allows.

![The Fleet tab as the admiral: roll-ups, alerts, ships, squadrons and squads](../screenshots/hp-fleet.png)

Why players use it:

- **Your screen, your layout.** Tabs of widgets on a grid, themes, detached tabs on other
  displays, and a laptop or tablet as a second screen.
- **You choose what you share.** Nothing about you leaves your PC until you turn it on. In a
  fleet you pick, field by field, what your card carries, and a field you leave off is never
  sent to anyone: not the host, not the CIC server, not an admin or admiral. Your aUEC balance,
  keybinds and sequences are never put on a card. See
  [What you share](Fleet-CIC.md#what-you-share).
- **Official telemetry, plus a few named log lines.** What Hardpoint shows comes from the game's
  telemetry service, plus a short list of contract lines from the game's log, which you can turn
  off. Every button on a dashboard goes through the telemetry service. It presses no keys and
  changes no game files. See [What Hardpoint reads, and what it never
  reads](../../README.md#what-hardpoint-reads-and-what-it-never-reads).

## Who it is for

- **Pilots and crew** who want a clear ship display laid out the way they like.
- **Haulers** who want their cargo grid, contracts and route in front of them, and shared with
  their crew.
- **Groups of friends** who want to see each other's status during a session, with no server to
  run: one player hosts from their own PC.
- **Orgs running events** on a CIC server, where an admiral and commanders build units and roles
  before the event, and members connect Hardpoint on the day.

## Pages

| Page | What it covers |
|---|---|
| [Install and set up](Install-and-setup.md) | Turn on the game's telemetry, the passphrase, the two ways to connect, download, verify, first run, which build you run, the tray, the settings folder, firewall prompts |
| [Dashboards](Dashboards.md) | Tabs, widgets and their types, holds, edit mode and the add list, Reload files and the load report, the default layout, themes, cell size, ship dashboards, detached tabs, import and export |
| [Cargo](Cargo.md) | The 3D cargo grid for your ship, modules, grid settings and auto-place, your contract list, and Share to CIC |
| [Map](Map.md) | A map with your route |
| [Ship crew](Ship-crew.md) | Share a ship's cargo, contracts and route with its crew, peer to peer or in a CIC event |
| [Making widgets](Making-widgets.md) | Fix, change or make a widget in JSON: the four layers, the two folders, widgets, types, actions and data, the hold, inSeat and shareable keys, sequences, themes, duplicate and edit, old files, what is refused |
| [Fleet with CIC](Fleet-CIC.md) | Join an org's event with a connection code, what you share, the fleet panel, the Fleet tab and Contracts on CIC |
| [Peer to peer](Fleet-P2P.md) | Host a small fleet from your own PC, or join a friend's |
| [Companion](Companion.md) | Show and use the game PC's Hardpoint on a paired laptop or tablet |
| [Stream Deck](Stream-Deck.md) | Hardpoint Fleet Status, an optional plugin with read-only fleet status keys |
| [Troubleshooting](Troubleshooting.md) | When something does not work |
| [Known issues](Known-issues.md) | What we have seen that is not fixed yet |
| [FAQ](FAQ.md) | Short answers |
| [Coming soon](Coming-soon.md) | What we are working on next |
| [For AI agents](For-AI-agents.md) | A summary and the key facts, for tools that read these docs |

## Start here

1. [Install and set up](Install-and-setup.md) Hardpoint, and turn on the game's telemetry.
2. Build your first dashboard: [Dashboards](Dashboards.md).
3. Hauling? Open the [Cargo](Cargo.md) and [Map](Map.md) tabs.
4. Fly with others: [Fleet with CIC](Fleet-CIC.md) or [Peer to peer](Fleet-P2P.md).
5. Something not working? See [Troubleshooting](Troubleshooting.md) and the [FAQ](FAQ.md).

## Licence and disclaimer

Copyright 2026 Spy Incognito Games. Licensed under the Apache License, Version 2.0; see
[`LICENSE`](../../LICENSE) and [`NOTICE`](../../NOTICE).

Hardpoint is an independent project. It is not made, endorsed or supported by Cloud Imperium
Games. Star Citizen and related names are trademarks of their respective owners.

The x-ray body widget's pictures are made from BodyParts3D, © The Database Center for Life
Science, licensed under [CC Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/).
We changed them (skin and bones only, posed, rendered as masks); see
[`pages/widgets/images/LICENSE-ASSETS.md`](../../pages/widgets/images/LICENSE-ASSETS.md).

Hardpoint is provided "as is", without warranties or conditions of any kind, and the authors
accept no liability for any damage arising from its use (Apache 2.0, sections 7 and 8). You
install and run it at your own risk. As with any public repository, review the code and verify
the release before you run it.
