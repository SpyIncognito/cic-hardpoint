# Making widgets

Every widget in Hardpoint 0.4.2 is drawn from JSON files. You can fix one, change one or make
your own in a text editor, then press **Reload files** in the add list. No rebuild and no restart
is needed. This page is the short guide. The full reference, with worked examples, is
[Widget format 3](../widget-format-v3.md).

## The four layers

A widget is built from four kinds of file:

| Layer | File | What it holds |
|---|---|---|
| Themes | `themes.json` | A shared font list, then each theme: colours, fonts, text sizes, bar style |
| Actions | `actions.json` | `actions`: what Hardpoint can send to the game. `data`: what it reads from the game |
| Types | `types.json` | The kinds of control and display: push buttons, latching buttons, rockers, readouts, bars, dials, lists, panels, and the drawings they use |
| Widgets | `widgets\*.json` | The add list. Each widget names its data, offers some types, and says which action each state sends |

Links run one way. A widget names its data, its actions, its types and its theme. A type never
names an action or a widget, and a theme names nothing. Every file starts with `"format": 3`.

## Two folders

**The shipped folder.** Hardpoint's own files sit in a `shipped` folder beside `hardpoint.exe`. It
comes in `hardpoint-windows.zip` on the releases page:

| Folder | What |
|---|---|
| `shipped\format3\` | Hardpoint's `themes.json`, `actions.json` and `types.json`, and `retire-types.json`. Its `themes.json` gives RSI and Drake their fonts only |
| `shipped\format3\widgets\` | Hardpoint's widgets |
| `shipped\catalog\` | The game's action names, and the add list's headings (`groups.json`) |
| `shipped\retire\` | How dashboards saved by older versions open |
| `shipped\themes\` | The RSI and Drake themes: their colours and the rest of their look |
| `shipped\tools\` | `convert-format3.py`, for old files ([below](#old-files)) |

A file there is used in place of the copy built into the exe. A file that is missing falls back
to the built-in copy, so the bare `hardpoint.exe` runs without the folder. Do not edit these
files: an update replaces them. Make your own instead.

**Your folder.** Your own files sit in Hardpoint's settings folder:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\Hardpoint\` |
| macOS | `~/Library/Application Support/Hardpoint/` |
| Linux | `~/.config/hardpoint/` |

```
themes.json
actions.json
types.json
widgets\
  my-widgets.json
images\
```

Each file is optional. A widgets file may hold one widget or many. Pictures a drawing uses go in
`images\`.

- Your files load after Hardpoint's and are merged with them by id. A new id adds to the list.
- Your file never replaces a shipped type, widget or theme. One with a shipped id is refused:
  "`<id>` is built in; give yours its own name".
- Actions and data are the one exception. Your `actions.json` may change `hold`, `inSeat`,
  `shareable`, `label`, `short` and `category` on a shipped entry, or mend its path after a game
  patch ([below](#actions-and-data)).
- Each file may be up to 4 MiB.

The **Load report** in the add list shows both folders, each with **Copy** for its path.

This PC loads every valid file, however many you add. A companion gets the whole widget list over
the relay link, capped at 1 MiB. A file of yours past the cap still works on this PC, and the load
report lists it under "Not sent to a companion".

## A widget

This is Hardpoint's Heart rate widget, `shipped\format3\widgets\heart-rate.json`:

```json
{
  "format": 3,
  "widgets": {
    "actor.heart_rate": {
      "name": "Heart rate", "category": "Actor",
      "tip": "Your heart rate as the game reports it.",
      "data": "actor.heart_rate", "theme": "default",
      "types": {
        "readout": { "type": "actor-heart-rate-readout" },
        "bar": { "options": { "scale": [40, 200] } },
        "pulse-strip": {},
        "pulse-sweep": {},
        "*": {}
      },
      "default": "pulse-strip"
    }
  }
}
```

| Key | What |
|---|---|
| `name`, `tip` | The add list's entry and its tip |
| `category` | The heading it sits under in the add list |
| `data` | What it shows: a data id from `actions.json`, an action id, or one data id per slot for a panel |
| `theme` | `"default"`. A widget draws in its tab's theme; a theme id here is read but not used in 0.4.2 |
| `types` | The choices the pane offers, one entry each ([below](#choices)) |
| `default` | The choice a new widget starts with |

### Choices

Each entry under `types` is one choice in the widget pane.

- The entry's name is a type id from `types.json`, or any name with `"type"` saying which type it
  uses. `"readout": { "type": "actor-heart-rate-readout" }` is Heart rate's own readout.
- `"name"` changes the name the pane shows.
- `"*": {}` offers every other type that fits the data. A type you add later shows under it after
  **Reload files**. Leave it out to offer only the types you list.

A choice says which action each state sends. This is part of Thrusters power,
`power-thrusters.json`:

```json
"push": { "type": "push-round-latching", "text": { "1": "THR" } },
"push-square": { "name": "Push, square key", "type": "push-square-momentary",
                 "states": { "pressed": { "action": "v_power_toggle_thrusters" } } }
```

- A state may take an action only where its type says `"action": true`.
- A state takes an action id, `{"set": "<position>"}` (a position of the widget's data),
  `{"next": true}` (the next mode), `{"sequence": "<id>"}` or `null` (nothing on purpose).
- A state you leave out gets a default from the data: a switch's on and off actions, its toggle,
  or a mode's positions. The push above sends thrusters on and off with no `states` at all. The
  load report says what each default became.
- `text` sets a text box's words by its id. A player may set them again in the widget pane.

## Types

A type says how a widget looks and how it is pressed. This is Hardpoint's
`push-square-momentary`, from `shipped\format3\types.json`, with its tip and text box left out:

```json
"push-square-momentary": {
  "kind": "basic", "name": "Push, square, momentary",
  "fits": ["switch"], "size": [2, 2],
  "drawing": { "use": "push-square" },
  "states": {
    "released": { "action": null, "image": "cap-up" },
    "pressed": { "action": true, "image": "cap-down" }
  }
}
```

- `fits` is the data kinds it can show: number, flag, text, state, switch, mode, action, list,
  sequence or panel.
- `size` is its starting size in cells. `drawing` is what it draws, here a shared drawing.
- `states` lists its states. Each takes an action (`true`) or does nothing (`null`). Which action
  is the widget's choice, never the type's.
- `textBoxes` are the words a player may change in the pane: titles, cap words, side words.
- `"kind": "sequence"` makes a sequence type ([below](#sequences)).

Your own types go in your `types.json`, each with a new id. Drawings, text boxes, panels and
controls are in [Widget format 3](../widget-format-v3.md), section 3.

## Actions and data

`actions.json` has two parts. `actions` is what Hardpoint can send. This is Eject:

```json
"v_eject": { "hold": true, "inSeat": true, "gameCategory": "seat_general", "category": "Actions: Seat" }
```

`data` is what Hardpoint reads. This is Speed:

```json
"ship.speed": { "label": "Speed", "short": "SPD", "kind": "number", "dataKind": "number",
                "path": "vehicle.state.flight.instruments.speed", "inSeat": true, "fallback": 0,
                "unit": "m/s", "shareable": true, "category": "Ship" }
```

A switch's data entry also names its `on`, `off` and `toggle` actions.

To add a value, put a data entry with a new id in your `actions.json` and press **Reload files**.
It shows in the add list as a widget with every type that fits, with no widget file needed. A new
data entry needs a `dataKind`.

### The hold key

A hold means the press goes only after 1.5 s held. A ring fills while you hold. Hold is set on the
action, in `actions.json`, and nowhere else: not on a widget, a type, a theme or a board.

- A press holds when the action it sends holds. On a switch, one side can hold and the other not.
  The Door locks widget holds to unlock, because `v_unlock_all_doors` holds and
  `v_lock_all_doors` does not.
- A `hold` key on a widget or a type does nothing. The load report notes it.
- To change a hold, set it in your own `actions.json`, `true` or `false`:

```json
{ "format": 3, "actions": { "v_unlock_all_doors": { "hold": false } } }
```

As shipped, 11 actions hold: self destruct, eject, emergency exit, power off, power toggle all,
open all doors, toggle all doors, unlock all doors, toggle all door locks, unlock all ports and
toggle all port locks. An action set to hold can never be a sequence step.

### The inSeat key

`"inSeat": true` means the action can be pressed, and the data shows, only while you sit in a
vehicle. On foot, such a control greys and does not press. It is set on the action or data entry
only. With telemetry off, everything counts as available.

### Actions the game does not list

A widget may name an action that is not in `actions.json`. It loads and is sent as written: the
game decides. The load report lists it under **Notes**, with the closest action id as a hint. It
has no hold and no inSeat until you add its entry to your own `actions.json`.

### The shareable key

Whether a value may leave your PC is set on its data entry, never in a widget. Every data entry
says `"shareable": true` or `false`, as Speed does above.

- A value is sent to your fleet only when it says `"shareable": true` **and** you tick it under
  **What I send**. Nothing is sent until you tick it.
- An entry you add is not shareable unless it says `"shareable": true`.
- A crewmate takes in only the values their own `actions.json` defines. See [Peer to
  peer](Fleet-P2P.md#share-any-value).

### Data paths: telemetry only

A data entry names where its value is in the game's telemetry: its `path`, such as
`vehicle.state.flight.instruments.speed` above.

- A path is dotted words of letters, digits and `_`. It is never a file path, a URL or a drive:
  "path "`<path>`" is not a telemetry path".
- An entry with a `source`, `file` or `log` key is refused: "data is read from telemetry only".
- A path into a part of the telemetry the game adds later loads with no new build, and shows no
  data until the game sends it.

## Sequences

A sequence is a widget on a sequence type: one press sends several actions in order. This is
Hardpoint's Flight ready, from `shipped\format3\widgets\sequences.json`:

```json
"seq.flight_ready": { "name": "Flight ready", "category": "Sequences",
  "types": {
    "key": { "type": "sequence-key",
             "states": { "pressed": { "steps": [ "v_flightready", { "pause": 3 },
                                                 { "set": "door_locks.on" }, { "set": "lights.on" } ] } } } } }
```

- A step is an action id, `{"set": "<data id>.<position>"}`, `{"next": true}` (the next master
  mode), `{"next": "<mode id>"}` or `{"pause": seconds}` (up to 60).
- The type says how many steps fit. `sequence-key` takes up to 20.
- An action set to hold cannot be a step, so a sequence never holds. `{"set": "door_locks.off"}`
  is refused, because unlocking holds. A step may not be another sequence.
- A **Sequence key** shows the sequence's name, then RUN with the step while it runs, then how it
  ended. A press runs it.
- A bezel button runs a sequence by its id less `seq.`: `flight_ready` here.

![Flight ready and Landing prep as Sequence keys and Combat ready and Shutdown as push buttons, with the widget pane on Landing prep: "Runs Landing prep: SCM, gear down, proximity assist on, lights on."](../screenshots/sequence-widget.png)

## Themes

`themes.json` starts with a shared font list, then the themes. Each theme names a `base` (`rsi`
or `drake`), its colours, a font per role and its text sizes. Put your own theme in your
`themes.json` under a new id, press **Reload files**, and pick it under **Settings** in edit mode
([Themes](Dashboards.md#themes)). A sample with a font of its own is in
`tests/fixtures/format3-samples/player/themes.json` in the repository.

## Duplicate and edit

The quickest way to start is a copy of a widget you like:

1. In edit mode, select the widget on a tab and press **Duplicate and edit** in its pane.
2. Hardpoint writes a copy into your `widgets` folder under a new id, for example
   `widgets\actor-heart-rate-copy.json`, named "Heart rate copy". It shows the path, with **Copy
   path**.
3. Press **Use the copy here** to put the copy on the tab in place of the original, or **Close**.
4. Open the file in a text editor, change it, save it, and press **Reload files**.

The copy is a widget of its own, with its own entry in the add list. Hardpoint's own widget stays
as it is.

On a companion, widgets are edited on the game PC: the pane says "Edit widgets on the game PC."

## Old files

Hardpoint 0.4.2 reads widget format 3 only.

- **Sequences you saved in 0.1.1** (`sequences.json`) still run, by bezel button and from the add
  list. 0.4.2 has no Sequences page: to change one, convert the file and edit the widget it
  becomes.
- **Themes you made in the 0.1.1 theme editor** (`themes.json`) still load. 0.4.2 has no theme
  editor: to change one, convert the file and edit the theme in JSON. The load report notes the
  file.
- **A widget file in format 1 or 2** is not read. The load report names it under **Refused**,
  with the command to convert it.
- **Catalog files from a test build before 0.4.2** (`catalog\values.json`, `catalog\actions.json`
  and `catalog\states.json`) are not read. The load report names each one under **Refused**, with
  the command to convert it. Your `actions.json` takes their place.

To convert, install Python 3 (free from python.org). Then open a Command Prompt in the folder
`hardpoint.exe` is in and run:

```
python shipped\tools\convert-format3.py player "%APPDATA%\Hardpoint"
```

It writes format 3 files in your folder: `sequences.json` becomes `widgets\sequences.json`, and old
themes become your `themes.json`. It moves the old files to `format2-old\` in the same folder; it
deletes nothing. Press **Reload files** to load the new files.

- A sequence you changed from one of Hardpoint's own, such as Flight ready, is kept as a copy named
  "(yours)", and the load report notes it. A bezel button or board key set to the built-in one
  still runs Hardpoint's steps, so point it at the "(yours)" copy.
- A built-in sequence you never changed is left out, since Hardpoint ships it.
- If you already have format 3 files, the converter adds to them by id. If an id there holds
  something else, it stops before writing or moving anything and names the clash, so your folder
  is left as it was.
- Old files an earlier run left in `format2-old\` unconverted are named and converted.

## When a file is wrong

A file is someone else's content reaching your screen, so Hardpoint checks every file and refuses
what it does not allow, with the file, the place in it and the reason. For example:

- a file that is not JSON, or has no `"format": 3`;
- a format 1 or 2 file: "is a format 2 file, which this Hardpoint does not read", with the command
  to convert it;
- a newer format: "is made for a newer Hardpoint (format 4); this one reads format 3";
- a shipped id: "`<id>` is built in; give yours its own name";
- a `data` id that is not in `actions.json`, or a path that is not telemetry;
- a sequence step whose action holds: "`<action>` is set to hold, so it cannot be a sequence
  step".

A fault inside a widget names the widget, type, control and state, for example
`x.shield_station: x-shield-station, control gimbals, state fire: no action and no default`.

What you see:

- The **Load report** lists what did not load under **Refused**. What loaded with a change (a
  dropped key, a default, an action the game does not list) is under **Notes**.
- A widget on your board whose file is refused shows **BROKEN** on its tile, with the file and the
  reason, and cannot be pressed. It keeps its place and settings.
- A broken shipped file does not break its widgets: they run on the last good version (**LAST
  GOOD**) or the built-in copy (**BUILT-IN COPY**).
- One bad file never stops the others.

Fix the file and press **Reload files**: the tile is back as it was. If a widget has frozen the
page, choose **Open dashboard without file widgets** in the tray menu, or add `?nofile=1` to the
dashboard's address in a browser.

To see what a widget sends and reads, turn on the debug log ([Troubleshooting](Troubleshooting.md#the-debug-log)).
