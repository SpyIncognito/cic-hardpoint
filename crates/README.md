# Crates

The Rust workspace. Each crate has its own README.

| Crate | What | Depends on |
|---|---|---|
| [`fleet-proto`](fleet-proto/README.md) | The fleet wire protocol shared with the CIC relay | (none of these) |
| [`sc-game`](sc-game/README.md) | The game's local telemetry API: gRPC client, shared link, replay and scrub | (none of these) |
| [`sc-core`](sc-core/README.md) | The control core: state model, values, catalog, engine and sequences | `sc-game` |
| [`sc-cargo`](sc-cargo/README.md) | Cargo: boxes, grids and the support rule, auto-place, places, the contract parser, the ledger and the route | (none of these) |
| [`sc-capture`](sc-capture/README.md) | The contract page reader: one picture of the game window on a press, the Windows OCR in two passes | (none of these) |
| [`sc-service`](sc-service/README.md) | The local bus, the portal and dashboard pages, the fleet client and the contract inputs (`hardpoint-service` binary) | `sc-core`, `sc-game`, `sc-cargo`, `sc-capture`, `fleet-proto` |
| [`sc-app`](sc-app/README.md) | The Windows desktop app (`hardpoint` binary) | `sc-service`, `sc-game` |

Build and test them all from the repository root (see the [root README](../README.md)), or one
at a time with `cargo test -p <crate>`. No crate uses unsafe code (`unsafe_code = "forbid"` for
the whole workspace), with one exception: `sc-capture` denies it instead, and only its
`src/win/win32.rs` allows it, for the Win32 window and GDI calls the capture needs.
