# Cargo: your ship's cargo grid and contracts

New in 0.4.2. The **Cargo** tab shows a 3D cargo grid for your ship, with a list of your
contracts beside it. It is a fixed tab, after **Fleet** in the tab bar. To hide the Cargo and Map
tabs, press **Edit**, then **Settings**, **All tabs**, and turn off **Show the Cargo and Map
tabs** under **Cargo and Map tabs**.

The Cargo tab is a plan only: nothing is sent to the game.

![The Cargo tab: the 3D cargo grid of a Drake Golem OX and three contracts, on demo data](../screenshots/cargo-tab.png)

## The first time you open it

A screen, **What the Cargo tab reads**, lists exactly what the tab reads, with both switches.
Press **Continue** to close it. The switches stay under the gear (**Sources**).

![The first-run screen: what the Cargo tab reads from telemetry, the game log and a capture](../screenshots/cargo-first-run.png)

## The cargo grid

The grid shows your ship's cargo space in 3D, with each box you placed. Above it, **Cargo Grid**
has the ship list. It has one entry per ship, with editions that share the same grids folded into
their base ship. The first entry, **Follow the game**, shows the ship you are in. Picking a ship
by hand holds until you pick **Follow the game** again, or until you sit in a different ship.
The list marks the ship you sit in "(in the seat)". Beside the list, Hardpoint says where the ship
came from:

- **auto by ship**: Hardpoint took the ship you are in from telemetry.
- **auto by ship · check the variant**: the ship's variant may differ; check it.
- **last seated · change it if different**: you are not in a ship now, so Hardpoint uses the one
  you last sat in. The list marks it "(last seated)".
- **picked by hand**: you picked the ship from the list.
- **pick a ship**: Hardpoint knows no ship yet. You can still record boxes. They wait as "to
  place" and move onto the ship once one is known.

**UNCONFIRMED** beside a ship or a grid means its shape comes from a chart or a guess and was not
checked in the game.

### Modules

A ship with cargo modules, such as the Galaxy, the Retaliator or the Aurora Mk II, gets a module
list per bay beside the ship list. Each module shows the ship's total with it, for example
"Cargo, 720 SCU". A module that is not in the game yet is greyed, with "(not in game yet)". A
module whose grid shape is not settled adds its stated SCU in brackets.

The game does not always say which module is fitted. When it does not, the line beside the ship
adds "check the module". The module you choose is kept per ship. When you change module, boxes on
grids that stay where they are. Boxes on grids the new module does not have go back to the queue,
and Hardpoint says how many.

### Grids: unload order and auto-place

The button above the grid, **Grids** (on a ship with more than one grid, **Unload order: not
set** or **Unload order: set**), opens the grid settings for this ship and module:

- **Unload**: a number per grid. 1 comes off first; grids with the same number come off together.
  A ship may bring its own order from its data. **Back to the ship's order** (or **Clear the
  order**) undoes yours.
- **Use in auto-place**: untick it to keep auto-place off a grid. You can still place boxes there
  by hand.
- **Swap port and starboard**: on a ship whose side names are a guess. Only the names change; the
  two sides are the same shape.

The panel also states the rule auto-place follows: the last delivery stop goes on the last-off
grids, and earlier stops go on the first-off grids while they fit. With no unload order set, every
grid fills from its far end, as if each had its own door.

![The Grids popover on a Galaxy with its cargo module, on demo data](../screenshots/cargo-grids-popover.png)

To move the view: drag to orbit, wheel to zoom, right-drag to pan. **R** rotates a box,
**Delete** removes it and **Esc** cancels.

Boxes you record wait as "to place". **Auto-place** puts them on the grid under the stacking
rule: a box needs support under it. A 2 SCU box can sit on two 1 SCU boxes, and a box with others
on top cannot be removed. You can also place a box by hand.

Auto-place keeps one empty slice between boxes for different delivery places, drawn hatched on
the grid and marked "gap". When the cargo would not fit, it drops gaps one at a time, from the
last deliveries first. Its message says how many gaps it dropped, and how much grid space is
switched off for auto-place.

### On a narrow screen

In a window 720 px wide or less, the grid sits above the contract list and the tab scrolls as one
column. When the grid's own view is narrower than 560 px, a ship with several grids shows one grid
at a time, with a picker under the bar: the arrows step to the grid before or after, beside its
name, size and box count.

![The Cargo tab at phone width, on demo data](../screenshots/cargo-phone.png)

## The contract list

The list shows your contracts, each with a letter (A, B, C). A letter stays with its contract
when the order changes. The numbers are route steps. Each contract lists its items by commodity,
pickup and drop-off, with the boxes the game gave you. Press **ROUTE** to order the list by the
route's stops; the route shows on the [Map](Map.md).

![A contract opened: its objectives and the boxes recorded for each item, on demo data](../screenshots/cargo-contract.png)

Hardpoint fills the list from these sources:

| Source | How it works | Switch |
|---|---|---|
| The game's telemetry | Always: your ship's class, where you are, your quantum destination and the tracked contract (its title, giver, current objective, objectives done and total, and end time) | none |
| The game's log | Hardpoint reads a few named contract lines, by field only: "Contract Accepted", "New Objective", ObjectiveUpserted, MissionEnded and EndMission. Contracts you accept show without tracking them | **Read contract lines from the game log**, on by default |
| Contract-page capture | Press **Capture contract page**. One press takes one picture of the game window. Hardpoint reads only the contract panel under PRIMARY OBJECTIVES and DETAILS, then drops the picture | **Screenshot capture**, on by default |
| Your own snip or text | Under **Paste text or drop an image**, paste a snip of the contract page or its text, or drop a picture | none |
| By hand | Type the contract, with a place search for each pickup and drop-off | none |

Telemetry shows only the top objective; the others update as each becomes the top one.

Everything works with both switches off: telemetry plus typing. A picture is never taken by
itself, and it is never saved or sent. The game window may be behind other windows, but not
minimized.

What Hardpoint reads from each line, and what it never reads (coordinates, kills or player
names): [What Hardpoint reads, and what it never
reads](../../README.md#what-hardpoint-reads-and-what-it-never-reads).

## Add a contract

Press **+ Add contract**, then choose **From the contract page** or **By hand**.

1. **From the contract page.** Open the contract in your mobiGlas first. Press **Capture contract
   page**, or paste or drop a snip under **Paste text or drop an image**.
2. **Check what was read.** Hardpoint shows each item with its amount, pickup and drop-off, the
   largest box, and how many objectives it found. A digit it could not read clearly is marked
   **check**, never guessed. Every value can be edited. After a capture, a hint says "the
   objective count comes from the game; if fewer, scroll the contract page and capture again".
3. Press **Add to ledger**.

![Add contract, from the contract page: the items read, with one amount marked check](../screenshots/cargo-add-from-page.png)

Capture works in Hardpoint on Windows, with English game text. If it cannot read the page, it
says why and offers pasting instead, for example "The game is minimised" or "No contract page was
found in the picture".

## A contract known in part

Telemetry sends only the current objective. When a contract has more deliveries than Hardpoint
knows, its card says so: "1 of 2 deliveries known · + Add item for the rest, or capture or paste
the contract page". Press **+ Add item** on the card to add the rest. In a direct connection from
another PC, the card leaves out capture and paste, and the opened contract says the game log and
capture are on the game PC, and that companion mode there reads every objective.

## Add an item

On a contract known in part, press **+ Add item** on its card. On any contract of yours, open it
and press **+ Add item**. Use it for a delivery the game has not sent, or one Hardpoint could not
read.

1. **Commodity**: search the game's commodity names, or type your own.
2. **SCU**: the item's total.
3. **Collect from** and **Deliver to**: the place search, as for a contract.
4. Press **Add item**.

![A contract card with "1 of 2 deliveries known" and the Add item form filled in, with the Drake Golem OX as last seated, on demo data](../screenshots/cargo-add-item.png)

An item you added shows **edit** (its commodity or SCU) and **remove**. The game never changes
its commodity or a total you set; it only updates its progress.

## When a contract ends

- When the game says a contract is complete, it shows **Done** and stays listed until you press
  **Clear**.
- If the game does not say (untracked or abandoned), press **Mark done** or **Clear** when you
  know.
- Contracts and boxes are kept across restarts until you clear them, in `cargo.json` in the
  [settings folder](Install-and-setup.md#settings-folder).

## Event mode

**Event mode** turns on by itself when the ship belongs to a fleet event. At the first drop-off,
with all boxes aboard, it shows "Share in game now, before you unload". It is a hint only:
Hardpoint does nothing in the game.

## Share it with your crew

In a peer-to-peer session, or a CIC event whose relay offers it, the ship's owner can pick a
crew with the **Crew** button above the grid. Only the crew get the ship's grid, contracts and
route. See [Ship crew](Ship-crew.md).

## Share to CIC

In a CIC event, you can put one of your contracts on the event's contract board, where everyone
in the event sees it. This is separate from crew sharing: the board gets the contract, never your
grid, box layout or route. It needs a CIC relay with the contract board (CIC 0.3.1 or later). A
peer-to-peer session has no board.

Each of your own contracts has a **Share to CIC** button, off until you press it. The first time,
Hardpoint shows what sharing sends:

> Share to CIC sends this contract to everyone in the event on CIC: its title (the game's own,
> which may name places or cargo), the ship it is planned on, the contract giver when known, every
> step's commodity, amount, pickup and drop place, and state, and whether you are in quantum
> travel. Others in the event can then ask you to share it in game. An admin or the admiral can
> remove it from the board. The event's relay can read it. Your grid, box layout and route stay
> with your crew. Stop sharing removes it from the board.

Every time, the dialog has one tick, **Include my location and heading on my shared contracts**:
"Everyone in the event sees where you are and your quantum destination, until you untick it or
stop sharing." It starts on, and Hardpoint keeps your choice. It sends place names only, never
coordinates, and only while your telemetry is fresh. Press **Share** to put the contract on the
board, or **Cancel**.

![The Share to CIC dialog: what is shared, and the location tick](../screenshots/cargo-share-consent.png)

Once shared, the contract card says **Shared to CIC**, with **Stop sharing**:

| The card says | What it means | What you can press |
|---|---|---|
| **Shared to CIC.** Loaded and delivered marks go by themselves. | The contract is on the board | **Stop sharing** |
| **Changed since shared.** | You edited it after sharing. The board still has the old version, but marks still go | **Update CIC** sends it as it is now, to the same row. **Stop sharing** |
| **Removed from the board by an admin.** Not shared. | An admin or the admiral took it off. Hardpoint never sends it again by itself | **Share to CIC** shares it again, as a new row |
| **Not shared: CIC board is full.** Share to CIC tries again. | The board holds 160 contracts, and it is full | **Share to CIC** |
| **Not shared: share limit reached (8 per player).** Share to CIC tries again. | You already have 8 contracts on this event's board | Stop sharing one, then **Share to CIC** |
| **Not shared: CIC refused it.** Share to CIC tries again. | CIC did not take it, for a reason this Hardpoint does not know | **Share to CIC** |
| **Shared, not on the board now.** | The CIC you are on cannot show contracts | Nothing: it goes back on when you are on a CIC that can |

![A contract CIC did not put on the board, saying why](../screenshots/cargo-share-refused.png)

The contract list marks a shared contract **on CIC**, **changed** or **removed**. You can share up
to 8 contracts at once. If the button is greyed, it says why: "This CIC can't show contracts yet",
"Needs a CIC server" (peer to peer, or not in a fleet), or "At most 8 contracts can be shared at
once: stop sharing one first."

Hardpoint sends your shared contracts again each time it connects to the event. Your
`cargo.json` keeps what you shared and your tick, never your location.

### Loaded and delivered marks

Each step of your own contract has a **Loaded** button: tap it when that step's cargo is aboard.
It then reads **Loaded ✓ · undo**; tap again to undo. The game never sets this mark: it is yours.
**Delivered ✓** shows when the game reports the drop-off done. On a shared contract, both marks go
to the board by themselves, with no Update CIC.

### Asks

Others in the event can ask you to share a contract in the game (see [Fleet with
CIC](Fleet-CIC.md#contracts-on-cic)). An ask shows as a line on the contract's card and in the
fleet panel, for example "Lark asks you to share A · Ore run." It makes no sound. Answer with one
of:

- **Share**: Hardpoint then tells you how: open the contract in the mobiGlas, press **Share** and
  pick that player. Hardpoint cannot share for you.
- **Not now**: the same player cannot ask again for that contract for 10 minutes.
- **Mute asks**: no more asks for the rest of the event.

An ask you do not answer ends after 10 minutes.

![A shared contract with an ask (Share, Not now, Mute asks) and a step marked loaded, with undo](../screenshots/cargo-shared-ask-loaded.png)

## On another PC

The game-log reader and contract-page capture run on the game PC. Use companion mode to see the
Cargo tab on a laptop or tablet: the companion's **Capture contract page** takes the picture on
the game PC, and only the read text reaches the companion. A companion cannot change the two
switches. In a direct connection from another PC, there is no game log or game window on that
PC, so add contracts by pasting text or by hand.

## Limits

- Door sides are not in the ship data, so no door is drawn. Without an unload order, auto-place
  fills each grid from its far end.
- Hanging grids are not modeled.
- The route order comes from the map, not from distances.

## See also

- [Map](Map.md): your route.
- [Ship crew](Ship-crew.md): who sees your ship's cargo.
- [Fleet with CIC](Fleet-CIC.md#contracts-on-cic): the contract board as others see it.
- [Install and set up](Install-and-setup.md#game-log-and-screenshot-switches): the two switches.
