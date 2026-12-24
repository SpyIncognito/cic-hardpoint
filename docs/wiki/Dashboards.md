# Dashboards

A dashboard is a set of tabs. Each tab is a grid of widgets that show your ship and character and,
for some, send game actions through the game's telemetry service when you click or tap them.

![The Corsair's ship dashboard in the Drake theme, on demo telemetry](../screenshots/dashboard.png)

## The top bar

| Control | What it does |
|---|---|
| Tabs | Switch tab. The **Fleet** tab appears once you are in a fleet ([Fleet with CIC](Fleet-CIC.md#the-fleet-tab)). The fixed **Cargo** and **Map** tabs come after it ([Cargo](Cargo.md), [Map](Map.md)), unless **Settings > All tabs > Cargo and Map tabs**, in edit mode, hides them. All three are hidden while you edit. When the tabs do not fit, the strip fades at its ends and shows arrows, and the open tab is scrolled into view |
| Dashboard name with a down arrow | The dashboard picker: the generic dashboard and one per ship ([below](#ship-aware-dashboards)) |
| Detach | Opens this tab in its own window on a display ([below](#detach-a-tab-to-another-display)) |
| Restore detached tabs | Shown when a tab has a remembered display: opens each such tab there |
| Settings | The game connection: address, passphrase and install folder. It opens without edit mode. The other settings are under **Edit**, then **Settings** ([below](#settings)) |
| Edit | Edit mode ([below](#edit-mode)) |
| Fleet | Shows or hides the fleet panel |
| Relay | Companion settings ([Companion](Companion.md)) |

In a window 560 px wide or less, the tabs get a row of their own under the tools. When the tools
do not fit, their row scrolls sideways.

## Widgets

In Hardpoint 0.4.2, one thing in the game is one widget. Landing gear is one widget. Heart rate is
one widget. Each widget is one entry in the **Add widget** list, and the ways it can look and be
pressed are its **types**. You add the widget once, then pick its type.

For example:

| Widget | Some of its types |
|---|---|
| Landing gear | 19 types: Gear lever (the default), Lamp, Switch key, Light switch, Gear, Landing gear key, Toggle button, Deploy key, Retract key, Action key, Readout, rockers and push buttons |
| Heart rate | 5 types: Pulse strip (the default), Readout, Readout with bar, Pulse sweep, Dial |
| NAV / SCM | Mode selector (the default), Rocker, two way, Rocker, three way, Key tile, next mode, Next mode button, Set NAV button, Set SCM button |
| Shields | Plan (the default), Plan with combat corners, Ring, Face bars, Outline with bars, Level arc, Level readout, Level bar |
| Port locks | Lock and unlock (the default), Lock ports key, and push buttons to lock, unlock or toggle the port locks |

A widget's actions are its presses, not entries of their own. The landing gear's deploy, retract
and toggle actions are the presses of its keys. A key that sets one position is a type of its own:
Landing gear has a **Deploy key** and a **Retract key**.

![Landing gear and Wing transform, each as its Deploy key and Retract key, with Landing gear's Gear lever and Wing transform's switch below](../screenshots/widget-deploy-retract-keys.png)

Every value, switch, mode, list and action in Hardpoint's `actions.json` has a widget, or is a
press of one. Where no widget file names one, Hardpoint makes the widget itself, with every type
that fits it. A value you add in your own `actions.json` gets a widget too ([Making
widgets](Making-widgets.md#actions-and-data)).

### Holds

Some actions need a hold: press and hold the button for 1.5 s to send them. A small ring in the
button's corner fills while you hold. A short press does nothing, so a stray click or tap cannot
fire them.

A hold is set on the action, in `actions.json`, and nowhere else. A press holds when the action
it sends holds. As shipped, these hold: self destruct, eject, emergency exit, power off, power
toggle all, open all doors, toggle all doors, unlock all doors, toggle all door locks, unlock all
ports and toggle all port locks. Every other action is a plain press. The tooltip over a press
says what it sends, and "(hold 1.5 s)" when it holds.

So one side of a switch can hold and the other not. **Door locks** holds to unlock and not to
lock. **Doors** holds to open and not to close. A key that toggles them holds both ways, since
the toggle actions hold.

The edit pane has no hold control. To change a hold, set `"hold": true` or `false` on the action
in your own `actions.json` ([Making widgets](Making-widgets.md#the-hold-key)). An action set to
hold can never be a step in a sequence, so a sequence never holds.

A toggle that the game can only flip (it has no separate on and off actions) is flipped only while
the game reports the other position. After one flip, a second press of that toggle is refused
until the game reports the first one, or about 5 s pass: "a flip was just sent; the next waits
for the game to report it". This stops two quick presses from undoing each other.

### The NAV/SCM switch

The NAV / SCM widget starts as the **Mode selector**, a sliding two-way switch, NAV and SCM. The
thumb sits on the mode the game reports, and halfway, with the target pulsing, while it changes.
At 4 x 4 cells and up it is drawn as a metal plate; smaller, it is flat. Its other types are
rockers and keys.

![The NAV/SCM switch, large and small, in the RSI and Drake themes](../screenshots/dash-nav-scm-switch.png)

### Rockers

A rocker shows the side the game reports pressed in and lit, and the other side raised. While the
game reports the change under way, as VTOL does while it deploys, the target side is outlined and
the tile reads "Moving to ON". After a press, until the game reports the new side, it reads "To
ON, waiting".

![VTOL as a rocker, horizontal and vertical: moving to ON while it deploys, and at rest with ON pressed in](../screenshots/rocker-moving.png)

### Gauges and cards

Some widgets have gauge types:

| Widget | Gauge types |
|---|---|
| Heading | Compass (the default), Compass tape |
| Health, Oxygen, Hunger, Thirst, Hull | Arc, Dial |
| G-force | G-force with peak, Dial. No alarm shows during quantum travel |
| Body temperature | Column |
| External temperature | Dial |
| Pressure | Dial |
| Heart rate | Pulse strip, Pulse sweep, Dial |
| Shields | Level arc |

A number with a range, such as a percentage, also has **Readout with bar**.

A saved board that holds an arc gauge (health, oxygen, hunger, thirst or hull) or a scale dial
(G-force, pressure or external temperature) opens with the same widget on its Arc or Dial type. A
shields arc opens as Shields on **Level arc**.

The **Tracked contract** card shows only what the game sends: there is no reward or objective
list. The **Quantum travel** card shows your quantum destination, the drive's state, the distance,
the time to arrival and quantum fuel.

### Port locks and ATC requests

These send a command. The game does not report what happened next, so they show only what was
sent.

**Port locks.** Its first type has **LOCK**, **UNLOCK** and a light marked **LAST SENT**.

- **LOCK** sends the game's lock all ports at once.
- **UNLOCK** sends unlock all ports after a 1.5 s hold, because that action is set to hold.
- The light reads **LOCKED** or **UNLOCKED**: the last lock or unlock the game accepted, from any
  window or the Stream Deck. A press the game refused does not change it. It shows what was sent,
  never whether the ports are locked, so a port you lock or unlock in the game does not change it.
- Hardpoint keeps the light, not the page. Every window shows the same one, and it stays after a
  page reload.
- It is cleared when Hardpoint restarts, and when you leave the ship's seat, since port locks
  work only in a seat. **Reload files** keeps it. Before the first command it shows only **LAST
  SENT**.

![The Port locks widget, wide and narrow, with the lock and unlock pushes: LAST SENT reads LOCKED after LOCK, and UNLOCK is mid-hold](../screenshots/port-locks.png)

![Two windows side by side: LOCK was pressed in the first, the second was opened later and never pressed, and both show LAST SENT LOCKED](../screenshots/ports-two-windows.png)

**ATC requests.** **Request ATC** and **ATC loading area request** each have three ATC types:
framed, teal key and line art.

- At rest the button reads **REQUEST**. When the game takes the press it reads **REQUEST SENT**
  for 1.5 s. A press never moves the button's layout.
- The game does not report ATC's answer, so there is no granted or cleared state. Check the
  game's own screen for that.

On the smallest cells (48 px), no text is drawn below 10 px. A widget drops its small words
first, such as **REQUEST SENT** or **LAST SENT**, before it shrinks its label.

### Panels

A panel is one widget that shows several values at once:

| Panel | Types |
|---|---|
| Body | Figure, X-ray |
| Boost | Boost meter |
| Fuel | Bars, Bars with a low warning |
| Shields | Plan, Plan with combat corners, Ring, Face bars, Outline with bars, Level arc, Level readout, Level bar |
| Power per system | Columns, Pips with output |
| Flight, HUD and gunnery settings | Settings list |
| Status grid | Tile grid |
| Session | Rows |
| Ship name and link | Strip |
| Zones | Chips |
| Atmosphere | Air key |
| Door status panel | Selector |
| Quantum travel | Card |
| Tracked contract | Card |

What they do not show, because the game does not send it:

- **Pips with output** shows no set pips. The game sends each system on or off only.
- The combat corners' **MSL LEFT** reads **NO DATA**: missiles left are not in the telemetry.
- **Zones** shows armistice and jurisdiction only.
- **Session** has no money row.

![Panel and gauge types on demo data: Shields ring, Body, the pulse types, Boost, Body temperature column, Atmosphere, Gravity, Health arc, G-force dial, Power, Heading tape, Zones, Session and Status grid](../screenshots/library-types.png)

## Edit mode

1. Press **Edit** in the top bar. The bar then shows **Settings**, **Add widget**, **Export**,
   **Import**, **Revert**, **Save** and **Done**.
2. To add a widget, press **Add widget** and pick it from the list. It lands on the grid in its
   default type, and the list shows a strip of its types. The line above the strip names the type
   it was added with. Pick one to change the type, or press **Keep it, back to
   the list**.
3. To change a widget, select it. Its pane opens ([below](#the-widget-pane)).
4. The side pane shows one thing at a time: **Settings**, one widget, or the add list. Opening
   one closes the others.
5. Drag a widget to move it, drag its corner to resize it. **Remove widget** takes it off.
6. Press **Save** to keep the tab, or **Revert** to drop your changes. **Done** leaves edit mode.
   The top bar shows **unsaved** while there are changes.

Limits: up to 20 tabs a dashboard and 200 widgets a tab. No two widgets may overlap.

### The add list

The list has one entry per widget, grouped under headings such as Flight, Ship, Actor, Power,
Panels and Weapons. The line under the search box says how many there are, or "1 of N shown"
while you search. A new install with no files of your own says "233 to choose from". Each widget
in your own files adds one. Each row's small line says how many types the widget offers, or what
kind of thing it is, such as "number", "on or off" or "action".

![Edit mode with the add list open: "233 to choose from", the Flight group, and Reload files and Load report at its foot](../screenshots/add-list.png)

- Type in the search box to find a widget by its name, its id, its group, the name of one of its
  actions or types, or an old name. "landing gear" finds Landing gear. A search for one of its
  actions finds it too, and the row then names that press.
- A search by a type's name does not find every widget that offers it. A search for "arc" finds
  Hull and Shields, but not Health. Search for the widget's own name instead.
- The menu beside the search box shows one group.
- A few entries are not widgets. A sequence you saved in 0.1.1 is one: its small line says "your
  own steps, not a catalog entry".
- **Reload files** and **Load report** are at the foot of the list
  ([below](#files-reload-and-the-load-report)).

![Landing gear just added: its 19 types, with In use on the Gear lever, Remove widget and Keep it, back to the list](../screenshots/add-list-gear-types.png)

### The widget pane

Select a widget in edit mode and its pane shows:

- **Shows**: the widget's name and group, with its tip. This is text: what a widget reads is set
  in its JSON file.
- **Presses**: the actions its type sends, as text.
- **Type**: every type the widget offers.
- A box for each of the type's text boxes, such as **Title** or **Button text**, as far as the
  type allows: change the words, the size, or nudge the text with the arrows. **Centre** puts it
  back. A box the drawing places offers its words only.
- **Reads**, in a fleet, on a widget that shows values: **Me**, or a crewmate
  ([Peer to peer](Fleet-P2P.md#share-any-value)).
- Its place and size on the grid.
- **Duplicate and edit**: writes a copy of the widget into your widgets folder, under a new name,
  for you to change in its JSON file ([Making widgets](Making-widgets.md#duplicate-and-edit)).

The pane offers choices only. It never changes what a widget reads or sends, a hold, or how it is
pressed. Those are in JSON.

![The widget pane for Landing gear as its Deploy key: Shows, Presses, the Type list, the Title text box, and Duplicate and edit](../screenshots/widget-pane.png)

![The widget pane for Heart rate as a Readout: the Title box, which takes text only, and the Reading box with its size, move arrows and Centre, then Reads](../screenshots/widget-edit-text-boxes.png)

### The grid grows

The **All tabs** settings say: "The grid fills the window and follows the widgets: drag one past
the right or bottom edge to make the grid bigger, and it shrinks again when they move back."

- In edit mode the grid fills the window in whole cells. It never ends short of a widget.
- To make a tab bigger, drag or resize a widget past the grid's right or bottom edge, by mouse
  or touch. The dashboard scrolls with it, and where you drop it is the tab's new edge.
- A tab can be up to 96 columns wide and 48 rows tall. In 0.1.1 it was always 24 columns.
- Columns and rows follow the widgets: move the far ones back and the tab gets narrower again,
  down to 24 columns, or shorter again, down to the row below the lowest widget. There is no Min
  rows field, and a rows value saved by an earlier build is not read.
- In use, the tab keeps its cell size. A smaller window scrolls to the far widgets; nothing is
  cut or squeezed. Where the grid runs past the window's edge, that edge fades, in use and in a
  detached window as in edit mode. This is by design: a wide tab scrolls sideways.

### Settings

Outside edit mode, **Settings** in the top bar opens the game connection only. So does a
`#settings` link, and the status strip while it says **Waiting for the game** or **Telemetry
off**.

In edit mode, **Settings** in the top bar has a switch at the top: **This tab** and **All tabs**.
The two never show together.

**This tab**:

- **Name**. A tab's rows and columns follow its widgets, so there is no rows field.
- **Tab theme**: a theme for this tab only, over the dashboard's. Saved with Save.
- **Move left**, **Move right**, **Duplicate** and **Delete tab** (it asks first, and any unsaved
  changes on that tab go with it). A dashboard keeps at least one tab.
- **Reset starter tab** puts the starter tab, the **Ship** tab of [the default
  layout](#the-default-layout), back as shipped.
- **Display and bezel**: the display the tab detaches to and its bezel buttons. These are saved
  at once, not with Save.

![Settings, This tab: Name, Tab theme, the tab buttons, Reset starter tab, Display and Bezel buttons](../screenshots/settings-this-tab.png)

**All tabs**: the dashboard's **Theme** and **Cell size**, **Debug** (the debug log,
[Troubleshooting](Troubleshooting.md#the-debug-log)), **Time**, **Ship name**, **Game
connection**, **Cargo and Map tabs**, **This build** and **Licences**.

![Settings, All tabs: Theme, Cell size, Debug, Time, Ship name and the start of Game connection](../screenshots/settings-all-tabs.png)

A tab wider than 24 columns cannot be read in full by 0.1.1: see [Import and
export](#import-and-export).

## Files, Reload and the Load report

Every widget in Hardpoint 0.4.2 is drawn from JSON files in four layers: themes, actions, types
and widgets. Hardpoint's own files sit in the `shipped` folder beside `hardpoint.exe`, and yours
sit in Hardpoint's settings folder. How to write or change one: [Making
widgets](Making-widgets.md).

**Reload files**, at the foot of the add list, reads every file again with the app open: the
shipped files and yours, all four layers. Every open board and companion then shows
the new files. No restart is needed. A clean reload says "Reloaded N files" in a short notice. When
a file was refused or not used, the notice names the first one and the load report opens.

**Load report**, beside it, opens the report at any time. It lists:

- **Refused**: each file that did not load, with the file, the place in it (a key, or a line and
  column) and the reason. Fix the file, then press **Reload files**.
- **Notes**: files that loaded with a change, each saying what was dropped, defaulted or guessed.
  An action the game does not list is noted here, with the closest match as a hint
  ([Troubleshooting](Troubleshooting.md#dashboards)).
- **Saved types no longer offered**: a widget on your board saved with a type it no longer
  offers. It draws in its default type until you pick another and save.
- **Not sent to a companion**: your files past the 1 MiB that a companion's widget list can hold.
  They still work on this PC.
- **Shipped files not used**: a shipped file that is broken, and what is used instead.
- **Fleet values**: how many values crewmates can send you ([Peer to peer](Fleet-P2P.md#share-any-value)).
- **Folders**: the shipped folder and your folder, each with **Copy** for its path and a line
  saying which format 3 files go there.

With nothing wrong it says "Every widget and catalog file loaded."

![The load report beside the add list: a format 2 widget file under Refused with the convert command, and Notes for an action Hardpoint does not know and a dropped hold key](../screenshots/load-report-old-format.png)

![The load report's Not sent to a companion section: widget files past the 1 MiB list, each marked as working on this PC](../screenshots/load-report.png)

On a companion the pane says "Edit widgets on the game PC." in place of these buttons.

### Broken and last-good widgets

A widget whose file is wrong stays on its tab with its place and settings. Only its own tile
shows it; the rest of the dashboard keeps working.

- **BROKEN**: the file does not read, fails its checks, or loaded before and is gone. The tile is
  hatched and gives the file and the reason, the same line as the load report. Hover and the
  widget's pane say it too. Nothing on a broken tile can be pressed.
- **LAST GOOD**: a shipped file is broken, so the widget runs on the version that last loaded.
  It still works. Hover names the file and why.
- **BUILT-IN COPY**: a shipped file was broken when Hardpoint started, so the widget runs on the
  copy built into Hardpoint. It still works.

Fix the file and press **Reload files**: the tile is back as it was. A file of yours can never
break one of Hardpoint's own widgets, since it can never use a shipped id.

![A BROKEN tile whose types.json is not JSON, beside three LAST GOOD tiles: Landing gear, Speed and Hull](../screenshots/broken-last-good.png)

A widget that fails while it draws says **STOPPED: DRAW ERROR**, with the error in its tooltip,
and one that is too slow says **TOO SLOW**.

To open the dashboard with every widget drawn from a file off, choose **Open dashboard without
file widgets** in the tray menu. In a browser, add `?nofile=1` to the dashboard's address. Since
every widget in 0.4.2 is drawn from a file, nearly every tile then says "File widgets are off for
this visit." Use it to get the page back when a widget has frozen it, then fix the file.

## The default layout

A new install starts with the default layout: a dashboard named **Generic** with two tabs, **Ship**
and **FPS**, in the RSI theme. It never replaces or changes a dashboard you already have. A new
ship dashboard can start from it ([below](#ship-aware-dashboards)). Sections a ship does not send,
such as shields or power, are greyed as a whole.

![The default layout on a new install: the Ship tab](../screenshots/dash-new-install.png)

## Cell size

Cells are square and keep their size. Choose the size under **Settings > All tabs > Cell size**
in edit mode: 48, 64, 72, 80 or 96 px (72 by default). It is saved at once, for the whole dashboard. A window
smaller than the tab scrolls; the grid never squeezes to fit.

A new install starts at 72 px where the window shows the whole layout, and at 48 px in a narrower
window. A ship dashboard made from **The default layout** gets its size the same way. A dashboard
you already have keeps its size.

## Themes

Two built-in themes ship with Hardpoint:

- **RSI**: dark slate, white condensed capitals, orange for selected, segmented bars.
- **Drake**: monochrome amber, monospaced capitals, dashed rules.

Choose the dashboard's theme under **Settings > All tabs** in edit mode (saved at once). A tab
can have its own theme, under **This tab**. A tab shows its own theme, else the dashboard's, else
RSI.

Themes are JSON files. To make your own, add it to your own `themes.json` under a new id and press
**Reload files**; it then shows in the theme lists ([Making widgets](Making-widgets.md#themes)).
There is no theme editor in 0.4.2. Themes you made in the 0.1.1 theme editor still load.

Every widget has the same frame: a lit top edge, a darker foot, a faint grid, an accent hairline,
corner ticks, a title header and a drop shadow. The accent is teal in RSI and the theme's accent in
Drake.

## Time

Under **Settings > All tabs > Time** in edit mode, choose the **Zone** (Auto uses this PC's) and the **Clock**
(24 or 12 hour). Fleet cards use it for their update times.

## Ship-aware dashboards

Hardpoint knows which ship you are in and learns which functions each ship reports.

**Greyed controls.** A widget for a function your ship does not report is dimmed and hatched
with `NOT ON SHIP` or `N/A`; hover for the reason. Nothing is removed or hidden. Hardpoint
remembers what it learned per ship; **Reset for every ship**, under **Functions a ship lacks**,
makes it learn again.

**Seat-only controls.** Some actions and values work only while you sit in a ship's seat (they say
`"inSeat": true` in `actions.json`). On foot, such a control greys: it does not press and does not
show its status, and it says why, "only in a ship's seat". In a tile with several controls, only
the seat-only ones grey. With telemetry off, nothing greys for this.

![On foot: the Gimbals locked push and the ATC request greyed beside the Gimbals locked readout, which still reads LOCKED; Wave and Heart rate are not greyed](../screenshots/seat-only-greyed.png)

**One dashboard per ship.** Open the dashboard picker (the dashboard's name in the top bar):

![The dashboard picker: the generic dashboard, two ship dashboards and the switch setting](../screenshots/dashboard-picker.png)

1. Get in the ship and press **Create a dashboard for this ship**. It starts as a copy of what you
   choose under **Start from**: one of your dashboards, or **The default layout** (the layout a new
   install starts with), in the maker's theme where Hardpoint has one (Drake for Drake ships, RSI
   for RSI ships).
2. Change it as you like. The generic dashboard stays as it was.
3. Tick **Switch dashboard when I change ship** to have Hardpoint show the right dashboard when
   you board another ship. Off by default: then the picker offers the ship's dashboard and you
   choose.

A dashboard you pick by hand stays until you change to a different ship. You can rename,
duplicate and remove ship dashboards in the picker; the generic one stays. Up to 40 dashboards.

**Ship name.** In edit mode, under **Settings > All tabs > Ship name**, give the ship class you are in a name of
your own. The status strip, dashboards and your fleet card use it. **Clear** brings back the
game's name.

## Detach a tab to another display

1. Go to the tab and press **Detach**.
2. Choose the display it opens on. Keep **Remember this display for the tab** ticked to have it
   open there next time.
3. Press **Open on display**.

![The Detach dialog with a display chosen and Remember this display ticked](../screenshots/detach-dialog.png)

A detached tab shows the tab only: no tab bar or edit controls, and the cursor hides after 2 s.
Edits you make in the main window show there at once.

- **Kiosk menu:** hold Escape, or the top left corner, for 2 s. It offers back to the tab, map
  bezel buttons, full screen, open the full dashboard and close the window.
- **Restore detached tabs** (top bar or tray) opens every remembered tab on its display. A display
  that is not connected is listed as such.
- Displays are remembered by name. A display with no name cannot be remembered, and two with the
  same name cannot be told apart.
- The **Fleet**, **Cargo** and **Map** tabs detach too; their display is chosen each time.

### Bezel buttons

Displays with bezel buttons (MFD frames that show up as a game controller) can drive a detached
tab:

1. Open the kiosk menu on the detached tab, or **Display and bezel** in the tab settings, and
   choose **Map bezel buttons**.
2. Press any bezel button: that picks the controller.
3. Press each button you want to map and choose what it does: an action, a sequence, a toggle
   (to a given state, or as a click) or master mode.
4. **Clear** removes one button, **Clear all** removes every one, **Relearn on another
   controller** starts again with the next controller you press.

Each change is saved at once.

## Import and export

- **Export** (in edit mode) saves the dashboard on screen as a JSON file. A Save as window opens
  at "Hardpoint dashboard - <dashboard name>.json". Afterwards Hardpoint shows where it saved the
  file, with **Open folder**. The file records the build that wrote it.
- **Import** reads a file and first shows a summary: how many tabs and widgets, what it would
  leave out and why, and how many buttons and bezel buttons send an action that needs a hold.
  When the file comes from a newer build, the summary says so: "The file is from a newer
  Hardpoint build". Nothing changes until you confirm. Confirming replaces the dashboard on screen.

An import keeps what it understands and lists the rest. It can name themes, but it cannot add
them: a theme name you do not have is left out. Files are at most 512 KiB.

**Dashboards from 0.1.1.** A dashboard saved or exported by 0.1.1 opens in 0.4.2 with each old
widget as the matching widget and type. An old lamp, readout, toggle or action button becomes a
type of the widget for the same thing, so the board reads as it did. A saved widget with no match
loads as it was.

**Going back to 0.1.1.** Export first. Hardpoint 0.4.2 saves a dashboard that holds a widget from
the add list, or a tab wider than 24 columns, in a newer file version that 0.1.1 cannot read. Every
widget you add in 0.4.2 is from the add list, so in practice every saved dashboard is in the newer
version. 0.1.1 refuses a dashboards file in a newer version and leaves it unchanged.

An export from 0.4.2 does not bring your widgets back into 0.1.1 either. 0.1.1's import says "The
file is from a newer version (schema 5)" and leaves out every 0.4.2 widget: "Unknown widget kinds
skipped: widget".

Before the first save of a day in a newer version than the file on disk, Hardpoint keeps the file
as it was, named with its version and the date, for example `dashboards.json.v2-2026-12-22.bak` for
a file from 0.1.1, in the settings folder. An existing copy is never written over. To go back to
0.1.1, put that copy back as `dashboards.json`.

A dashboards file from a build older than 0.1.1, with one dashboard only, is kept as
`dashboards.json.bak` at the first save.
