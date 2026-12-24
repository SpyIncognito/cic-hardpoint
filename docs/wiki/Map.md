# Map: your route

New in 0.4.2. The **Map** tab shows a star map with your route. It is a fixed tab, after
**Fleet** in the tab bar, next to **Cargo**. It is shown only: nothing is sent to the game.

![The Map tab: the Stanton star map with the route, and the route steps beside it, on demo data](../screenshots/map-route.png)

## What it shows

- **A star map per system**: Stanton, Pyro and Nyx. Pick a system with the buttons at the top
  left. Click a planet to open its own view.
- **The route steps**, under **Route · suggested**, grouped by system and planet, with the free
  SCU after each step. The contract letters (A, B, C) stay with their contracts.
- **Where you are** ("you are here"), live from telemetry, when the game reports it.
- **Where you are heading** ("Heading to"), from the game's quantum destination.

The route comes from your contracts on the [Cargo](Cargo.md) tab: their pickups and drop-offs.
With no contracts it says "No stops yet: add a contract with its pickup and drop-off on the Cargo
tab." A dashed badge marks a pickup at another location.

The map is not to scale. Directions and rings follow the reference maps, and the route gives an
order only, with no distances yet. No map text is drawn under 10 px. The route line bends round
the name plates instead of passing under them, and gateway names sit clear of their icon.

## Share it with your crew

When you share a ship, its crew get the ship's route along with its grid and contracts. Others
in the session or event get nothing from it. See [Ship crew](Ship-crew.md).

## See also

- [Cargo](Cargo.md): the cargo grid and contract list.
- [Ship crew](Ship-crew.md): who sees your ship's route.
