# Changelog

The main changes in each public release of Hardpoint, newest first. For details and upgrade steps, see the release notes on the [Releases page](https://github.com/SpyIncognito/cic-hardpoint/releases).

## 0.4.2 (24 December 2026)

This is the first public release since 0.1.1, built for Star Citizen 5.0 LIVE.

`hardpoint.exe` is built from the commit tagged `v0.4.2`, `7ae2fe0` (the app shows it under **Edit**, **Settings**, **All tabs**, **This build**). Its SHA-256 is `66e29e41e3160217808a3fcab0c1e4118e99ed323ccaf4804abb551c9ff0e064`; the hashes of the zip and the Stream Deck plugin are in `SHA256SUMS` on the release page. Later commits that change only the docs do not change the exe.

### Added

- **One widget per thing, with types.** The add list has one entry for each value or action, such as Landing gear or Heart rate, and you pick its type: a lamp, a switch, a dial, a readout and more. Settings with on, off and toggle keys are one widget each, and Shields and Status grid are one widget each. Boards saved by 0.1.1 open with every widget in place, and old names still find each widget.
- **Widgets from files.** Widgets are built from four kinds of JSON file: themes, actions, types and widgets. You can add your own or change a setting without a new build. **Reload files** picks up a change, and the **Load report** says what loaded and why a file did not. Your files add to the shipped ones and never replace them. See [Making widgets](docs/wiki/Making-widgets.md).
- **Sequences as widgets.** A sequence (several actions from one press, with pauses) is a widget in JSON. Sequences you saved in 0.1.1 still run.
- **Seat-only controls.** A control that works only in a seat is grey on foot, says why, and does not press.
- **Debug log.** A Settings checkbox, off by default, writes the actions sent, the game's replies and the data read to `hardpoint-debug.log` in the settings folder (2 MiB, one older copy). Attach it to a bug report.
- **Share any value.** Mark a value `"shareable": true` in your own actions file, such as your heart rate, and it can be ticked under **What I send**. It goes to each player in a peer-to-peer session whose own Hardpoint defines it, and every value Hardpoint ships is defined already. A value the game adds later needs only a JSON entry on both sides. CIC events keep their fixed card fields.
- **Cargo tab.** A 3D cargo grid for your ship, with your contracts beside it and **Auto-place** to pack the boxes. Ships with cargo modules get a module choice per bay, and **Follow the game** picks the ship you are in.
- **Contracts.** Add a contract by capturing the game's contract page, by pasting a snip or by typing it. Hardpoint can also read a few contract lines from the game's log. Both can be switched off.
- **Map tab.** A star map per system with your route, where you are, and where you are heading.
- **Ship crew sharing.** A ship's owner picks a crew, and only the crew see the ship's grid, contracts and route, end to end encrypted. Works peer to peer, and in a CIC event when the relay supports it.
- **Share to CIC.** Share a contract to a CIC event's contract board, then update it or stop sharing. Each contract stays off until you press **Share to CIC**. Mark each step as loaded yourself; delivered marks follow by themselves. Ask another member to share a contract on the board, and answer their asks (share, not now, or mute). A contract on the board shows when its owner has dropped and may be back shortly. If CIC does not take a contract (the board is full, or you already share 8), the contract says why. Needs a CIC relay with the contract board (CIC 0.3.1 or later).
- **Connect from another PC.** Point Hardpoint at the game PC's address, or use companion mode as before.
- **New readouts and actions for 5.0**, among them location, quantum travel, the tracked contract, game state, FPS and ping, and your CrimeStat (shown to you only). The game's 5.0 actions are built in.
- **New widgets and types:** a heading compass, quantum and contract cards, more shield and status types, port locks, ATC request buttons and a NAV/SCM switch.
- **A default layout** for new installs, which new ship dashboards can start from.
- **Location as a card field**, off until you turn it on. Place names only.
- **Settings** shows which build you run, and has a **Licences** section.

### Changed

- Setup is for 5.0 LIVE only, and Hardpoint now uses the game's telemetry passphrase (**Find it for me** reads it for you).
- A new standard widget look and frame, and no text under 10 px on the smallest cells.
- In edit mode, the dashboard grid grows as you drag a widget past its edge. A tab's rows now follow its widgets, so there is no Min rows field.
- A press and hold is set per action, in the actions file, and a player can change it in their own. A few actions ship with one, such as self destruct, eject, unlocking the doors and opening all doors. A held action cannot be a sequence step.
- Starting a second Hardpoint asks whether to close the one already running. Closing the window reminds you that Hardpoint keeps running in the tray.
- **Export** opens a Save as window.
- The fleet protocol moves to 2.3. New features are offered only to apps that support them, so older versions stay connected.

### Known issues

- A widget's own `theme` key is read but not drawn yet; widgets draw in their tab's theme. Planned for the next release.

### Removed

- The theme editor. Themes are JSON files, and each tab still picks its theme. Themes you made in the editor still load.
- The sequence editor. Sequences are JSON widgets now (see Added).
- **Hide when this ship lacks it.** A control the ship cannot use greys instead.

### Fixed

- The N/A mark on a greyed key no longer covers its label.
- A long widget tip no longer widens the edit pane past the screen.

## Independent project

Hardpoint is an independent project by Spy Incognito Games. It is not made, endorsed or supported by Cloud Imperium Games. Star Citizen and related names are trademarks of their respective owners.
