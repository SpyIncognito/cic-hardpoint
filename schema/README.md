# schema

`sc_game_telemetry_v1.proto`: Star Citizen's local telemetry API (`sc.game.telemetry.v1`), as the
game serves it on `127.0.0.1:2942`. It is this project's own file, not the game publisher's: only
the messages and fields Hardpoint reads, with the names and field numbers the game uses (the
interface facts needed to talk to it). The file header names the game build and the SDK it was
checked against.

It is the single source for every client:

- [`sc-game`](../crates/sc-game/README.md) compiles it at build time.
- The contract tests in `crates/sc-service/contract/` load it to run a fake game.
- Other clients (such as the Stream Deck plugin) vendor it from here.

The service has three calls: `TelemetryStream` (a stream of frames), `ListTriggerableActions` and
`TriggerGameAction`. Fields the game sends that are missing here are ignored when decoding, so a
newer game build does not break the client. Re-check the file against each new game build.
