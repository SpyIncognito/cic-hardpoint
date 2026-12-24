# Widget format 3

Hardpoint is a framework: a grid and some functionality. What goes in the grid comes from JSON files
that anyone can extend without a rebuild. Format 3 splits those files into four layers:

- **Themes** hold the look: fonts, colours and text sizes.
- **Actions** hold what Hardpoint can send and read, and each action's settings, such as hold and
  inSeat.
- **Types** are the kinds of control and display: a push button, a latching button, a rocker
  switch and so on.
- **Widgets** are what the add list offers. Each one draws on the other three.

The layers link one way only, with no loops. The board shows widgets and does not configure them;
the only thing you set on the board is the text in a widget's text boxes.

Older formats are described in [widget-format-older.md](widget-format-older.md).

## 1. The four layers

Links run one way only: themes, then types, then widgets; and actions, then widgets. A type never
names an action or a widget. A theme names nothing.

| Layer | Shipped file | Holds |
|---|---|---|
| themes | `themes.json` | A shared font list at the top, then each theme: colours, a font per role (title, label, value), sizes per role, bar style and leading zeros. |
| actions | `actions.json` | `actions`: what Hardpoint sends, each with `label`, `short`, `category`, `gameCategory`, `hold` and `inSeat`. `data`: what Hardpoint reads (values, switches, modes and lists), each with `label`, `short`, `category`, `inSeat`, `shareable`, `scale` and `unit`. A switch or mode names its own on, off, toggle or position actions here. |
| types | `types.json` | `drawings`, shared by many types, and `types`: push buttons, latching buttons, rockers, readouts, bars, arcs, dials, lists and panels. |
| widgets | `widgets/*.json` | The add list. Each widget names its heading (`category`) and its data, lists the types it offers, assigns the action for each state that takes one, may set text, and names its `theme`. |

Every file starts with `"format": 3`.

### Your own files

Put your own `themes.json`, `actions.json`, `types.json` and widget files in your Hardpoint settings
folder, beside Hardpoint's. Hardpoint's own files sit beside the exe and an update replaces them, so
never edit those.

- Your files are merged with Hardpoint's by id. A new id adds beside the built-ins.
- A shipped type, widget or theme id is refused, never replaced. Give yours a new id (the samples
  start theirs with `x-` or `x.`).
- An action or data entry is the one exception: your `actions.json` may set `hold`, `inSeat`,
  `shareable`, `label`, `short` and `category` on a shipped id, or mend a shipped path or a switch's
  actions after a game patch. A mended entry shows with a mark.
- **Reload files** reads all four layers again and swaps them in as one. A shipped file that does
  not read keeps its last good version. A file of yours that fails is refused and named; for your
  `actions.json` or a theme file, its last good version stays in use. The load report says why.
- A format 1 or 2 file in your folder is not read. The load report names it, with the way to
  convert it: run `python shipped/tools/convert-format3.py player "<your Hardpoint folder>"` with
  Python 3, in the folder hardpoint.exe is in. It converts `widgets/*.json` (format 2) and each
  `widgets/<folder>/widget.json` (format 1 or 2), and moves the old files to `format2-old/`.
  It adds to a format 3 file already there, by id. If an id there holds something else, it stops
  before writing or moving anything and names the clash. Old files an earlier run left in
  `format2-old/` unconverted are named and converted.
- A format 1 catalog file (`catalog/values.json`, `catalog/actions.json` or `catalog/states.json`)
  is not read either. The load report names each one, with the same command.
- The converter turns a 0.1.1 `sequences.json` into `widgets/sequences.json` and an old editor
  `themes.json` into format 3. A built-in sequence the player changed becomes `seq.<id>.mine`, named
  "(yours)", with a load report note; a built-in it never changed is left out. A button set to the built-in id
  still runs the shipped steps.
- RSI and Drake take their colours and the rest from `shipped/themes/rsi.json` and `drake.json`.
  The shipped `format3/themes.json` gives them only the shared font list and their role fonts.

## 2. Actions and data

```json
{ "format": 3,
  "actions": {
    "v_power_toggle_thrusters": { "label": "Power: toggle thrusters", "short": "THR", "category": "Power",
                                  "gameCategory": "spaceship_power", "hold": false, "inSeat": true } },
  "data": {
    "power.thrusters": { "label": "Thrusters power", "short": "THR", "dataKind": "switch",
                         "toggle": "v_power_toggle_thrusters", "on": "v_power_set_thrusters_on", "off": "v_power_set_thrusters_off",
                         "path": "vehicle.state.power.engines", "inSeat": true, "shareable": false } } }
```

- **hold** is set on the action and nowhere else. It is never set on a widget, type, theme or
  board. A widget state that sends a held action inherits the hold. A hold key on a
  widget or type has no effect and is named in the load report; one saved on a board is dropped.
- The hold belongs to the state being entered. A latching button whose off action holds and whose
  on action does not is a plain press to turn it on and a hold to turn it off; the hold ring shows
  only for the press that needs it. `{"set": ...}` and `{"next": true}` are resolved to the action
  really sent before its hold is read.
- **inSeat** is set on the action or data entry. `true` means it can be pressed, and its status
  shows, only while you are seated in a vehicle; `false` means always. Out of the seat the control
  greys and its press is off. With telemetry off, or no seat reported, everything counts as
  available. In a tile with several controls each greys by its own action or slot, so one dead key
  does not grey the readings beside it.
- **Actions the game does not list** load and send as written. If the game does not know the action,
  nothing happens, and the debug log shows what was sent. The load report notes it as not in actions.json. Such an action has no hold and no inSeat
  until you add its entry to your own `actions.json`.
- **Data kinds:** number, flag, text, state, switch, mode, action, list, sequence and panel. A
  data entry gives its kind as `dataKind`.

## 3. Types

A type gives its size, the data kinds it fits, its drawing, its text boxes, and its states. For each
state it says only whether it takes an action (`true`) or does nothing on purpose (`null`). Which
action is the widget's business.

```json
"push-button-latching": { "kind": "basic", "name": "Push button (latching)", "fits": ["switch"],
  "size": [2, 2], "min": [2, 2], "latch": true,
  "drawing": { "use": "push" },
  "states": { "off": { "is": "off", "action": true, "image": "cap-up" },
              "on":  { "is": "on",  "action": true, "image": "cap-down" } },
  "textBoxes": [ { "id": 1, "role": "value", "font": "theme", "placed": "drawing", "show": "short",
                   "default_text": "", "editable": { "text": true } } ] }
```

| Key | Means |
|---|---|
| `kind` | `basic` (the default) or `sequence`. |
| `fits` | The data kinds it fits. It is offered only where it fits and its `needs` pass. |
| `size`, `min` | The default size and the smallest it draws well, in cells. |
| `drawing` | A list of layers, a drawing of its own, or `{"use": "<drawing id>", "options": {...}}`. |
| `states` | Each state: `action` (`true` or `null`), `is` (`on` or `off`), `image` (a layer group to show), `drawing` (layers drawn over the shared ones in this state), and `steps` on a sequence type. |
| `controls` | Several presses in one tile (section 3.3). |
| `slots` | A panel's named data inputs with their kinds, `?` for optional ones. |
| `textBoxes` | The words on the tile (section 3.4). |
| `latch` | The type latches: a press goes to the next state and stays there. |

### 3.1 When a state's action fires, and which state is drawn

- A state's action is the press that takes the widget into that state. On the latching push,
  pressing while off sends the `on` state's action, and pressing while on sends the `off` state's.
- A momentary type (one with a `null` state) goes to its action state, sends, and draws its rest
  state again between presses.
- A state is drawn when the game reports the position its action sets. A state named after a
  position of the data (`on`, `off`, `nav`, `scm`) is drawn for that position. A state whose action
  sets nothing the game reports is drawn after its press, until another press.

**Defaults.** A state that takes an action and is given none gets one, in this order:

1. A state named as one of the data's positions (or marked with `is`) takes the action that sets it.
2. A single action state gets the switch's toggle, the mode's next position, or the action itself.
3. For a mode only, the action states take the positions in order.

A switch type whose states are not named on and off must mark them with `"is"`; without that a
widget has to assign the actions itself, and `"*"` does not offer the type. Order never decides on
and off. A state with no default and no assignment is refused at load, by name. The load report says
what each default became.

### 3.2 Drawings

A drawing is format 2's look keys, moved here unchanged: `let`, `layers`, `icons`, `tables`,
`images`, `masks`, `image`, `pressedMs`, `pressEach`, `press`, `state` and `needs`. It lists the
options it offers in `optionsOffered`; a type sets their values in `drawing.options`. The two rockers
share one drawing and set `"orientation"` to `horizontal` or `vertical`.

**Press areas name states, never sends.** An area names a control and a state, or the control's
`next` state:

```json
"press": [ { "id": "left", "state": "left", "x": "...", "y": "...", "w": "...", "h": "...", "show": "state.left.can" } ]
```

The state's assignment decides what is sent. A type with no press areas is pressed as a whole tile.

**The names a drawing reads**, besides the slot's (`slot.value`, `slot.text`, `slot.tone` and the rest):

| Name | Is |
|---|---|
| `state.<n>.on` | The game reports what the state's assignment sets; for an assignment that sets nothing reported, it was the last press. |
| `state.<n>.waiting` | A press into the state is waiting for the game. |
| `state.<n>.can` | The state has an assignment that can be sent now (seat included). |
| `state.<n>.label` | The words for what it sets: the position's label, else the action's short word. |
| `state.<n>.hold` | Entering it holds. |
| `control.<c>.lit` | The control shows on. |
| `control.<c>.can` | Any of its states can be sent. |
| `control.<c>.step` | Its press's timed step: pressed, sent or refused. |
| `control.<c>.label` | The words for the action it is given. |
| `control.<c>.state.<s>.on`, `.waiting`, `.can`, `.label`, `.hold` | As the state names, per control. |
| `text.<id>` | The text of a text box the drawing places. |

The `state.*` names are the main control's. So swapping left and right in a widget swaps both the
send and the words.

### 3.3 Controls

A type may have `controls`: named press groups, each with its own `states`, `latch` and `is` marks.
A control may name a panel `slot` whose switch or mode it shows and sets. A type without `controls`
has one control, `main`, made of its top-level states.

- A widget assigns per control: `"controls": {"decoy": {"states": {"fire": {"action": "..."}}}}`.
- A control with a slot takes that switch's own on and off actions by default.
- `next` is a press target. A state named `next` is refused.
- A type with any control that takes an action cannot read a crewmate, so a tile never shows a
  crewmate's shields while its key fires yours.
- A fault is named by widget, type, control and state, for example
  `x.shield_station: x-shield-station, control gimbals, state fire: no action and no default`.

### 3.4 Text boxes

Every word a creator or player may set is a text box: titles, cap words, side words and row names.
A drawing's own text layers draw live readings only.

| Key | Means |
|---|---|
| `id` | A number counting up within the type. |
| `name`, `hint` | The box's heading in the pane and its help line. Without a name, a title box is headed Title and any other `Text <id>`. |
| `role` | `label`, `title` or `value`: picks the theme's font and size. |
| `font` | `"theme"` (the theme's font for the role), or a name from the themes' shared font list. A name not in the list falls back to the role's font, and the load report names it. |
| `placement_center` | `[x, y]`: numbers are pixels on the type at its own size with 48 px cells, scaled with the tile ("a pixel left and pixel top measurement"); a formula is in the tile's own pixels, over the drawing's names (`"pad + fsLabel"`). The text grows out from the point. |
| `placed` | `"drawing"` in place of `placement_center`: the drawing places the text, reading it as `text.<id>`. Its size and place are the drawing's, so the pane offers its text only. |
| `align` | `center` (the default), `left` or `right`. With left or right, the point is that edge of the text. |
| `size` | A pixel size, or a formula. |
| `fit` | A formula: the room the text may take. |
| `default_text` | Its words with nothing else set. |
| `show` | A live field (`label`, `short`, `value`, `unit`, `count`) or a formula. `label` is the widget's name. |
| `tone` | A formula for its colour tone. |
| `editable` | `text`, `size` (`[min, max]`) and `move` (pixels either way): what the pane offers. |

A box shows, first that is set: your text on the board, the widget's `text`, the type's
`default_text`, then its `show` field. An empty box draws nothing.

**Fixed words still drawn.** A few shipped drawings still draw words of their own that are not
live readings. Earlier builds drew them too; each stays until its drawing gains a text box,
which is a change to the drawing and to every type that uses it, not made in 0.4.2:

| Words | Drawings | Where they are drawn |
|---|---|---|
| ON, OFF | `light-switch`; `rocker-window`, `power-thrusters-rocker-window` | On the light switch, the marks at its two ends, lit by the side the game reports. On the rocker windows, the side in the "To ON" status line while a press waits. |
| UP, DN | `lever` | The marks at the lever's two ends, lit by its position. |
| GUN, MSL | `rocker-gun-msl`, `rocker-gun-centre-msl` | The weapons mode rocker's side words and its status line. |
| THR, SHLD, WPN, RADR, LIFE, COOL, GRAV, EMIT, PLNT | `power-columns`, `power-pip-stack` | The power panel's column heads, one per system the drawing lays out; the values under them are live. |

The other capital words in the shipped drawings (MOVING, NO DATA, LOCKED, READY and the like) are
live readings: they say what the game reports.

### 3.5 Sequence types

A sequence type sends several actions, with pauses in seconds between them, from one state.

A sequence type's action state holds `steps`, a count of step slots. It fits the data kind
`sequence` only, so `"*"` never offers it on a single action. A widget fills up to that many steps;
a pause takes a slot. One press runs the steps in order.

A step is an action id, `{"set": "<data id>.<position>"}` (any position of a switch or mode),
`{"next": true}` (the master mode's next position) or `{"next": "<mode id>"}` (another mode's),
or `{"pause": seconds}`. A step that is none of these, or names no data's position or no mode, is
refused at load by widget and step. There are no other checks on what a step sends. A step whose action holds
(after your own `actions.json`) is refused at load and at run, by widget and step. A step may not be
another sequence.

## 4. Widgets

```json
{ "format": 3,
  "widgets": {
    "power.thrusters": { "name": "Thrusters", "category": "Power", "data": "power.thrusters", "theme": "default",
      "default": "push-button-latching",
      "types": {
        "push-button":          { "states": { "pressed": { "action": "v_power_toggle_thrusters" } }, "text": { "1": "THRUSTERS" } },
        "push-button-latching": { "states": { "on":  { "action": "v_power_set_thrusters_on" },
                                              "off": { "action": "v_power_set_thrusters_off" } } },
        "*": {} } } } }
```

- **Choices.** Each entry under `types` is a choice in the pane, under the one widget. `"*"` offers
  every other type that fits. `default` names the type a new tile takes.
- **Assigning.** A state may be given an action only if its type says `"action": true`. The forms:
  an action id; `{"set": "nav"}` (a position of the widget's data, under the flip guard);
  `{"next": true}` (the next mode); `{"sequence": "id"}` (a sequence widget by its lasting id, for
  old boards and bezel buttons); and `null` (nothing on purpose). A panel's assignment may add
  `"slot": "<name>"`.
- **Defaults** fill every state the widget leaves out (section 3.1), so `"*"` and a generated widget
  work with no assignment. The widget's assignment always wins.
- **Text.** `text` sets a type's text by box id. You may set it again on the board.
- **Category** is the add-list heading. Heading order and renames stay in `groups.json`.
- **Theme.** `"default"` (the tab's theme), or a theme id. In 0.4.2 a widget's own theme is read but
  not drawn: every widget draws in the tab's theme, else the dashboard's, else RSI.
- **Generated widgets.** A data entry with no widget file gets one, offering every type that fits.
  So a value you add to your `actions.json` appears in the add list without a widget file.

## 5. The board

The add list and the widget pane show choices only: the type, the text boxes (text, and size and
move where the type allows; a box the drawing places says text only), and the tile's size and
place. There is no hold or inSeat control; those are on the action. Bezel mapping, the crewmate
reads picker, the tab's theme, Duplicate and edit (which writes a format 3 copy to your widgets
folder) and the fleet board editor stay.

## 6. Worked examples

The sample files are in `tests/fixtures/format3-samples/`, with the player samples in its `player/`
folder. The engine's tests (`tests/js/widget-format3.test.js`) draw every one.

### The Thruster

The widget above. On `push-button` the one action state is assigned the toggle and the cap reads
THRUSTERS. On `push-button-latching` the `on` state sends the on action and the `off` state the off
action; the game's report of thruster power decides which is drawn, so the next press is always
the other one. `"*"` adds every other type that fits a switch and says which state is on.

If you set `"hold": true` on `v_power_set_thrusters_off` in your own `actions.json`, turning the
thrusters on stays a plain press and turning them off needs the hold, with no change to the widget.

### The sequence

```json
"push-button-3-sequence": { "kind": "sequence", "name": "Push button (3 sequence)", "fits": ["sequence"],
  "size": [2, 2], "drawing": { "use": "push" },
  "states": { "released": { "action": null, "image": "cap-up" },
              "pressed":  { "action": true, "steps": 3, "image": "cap-down" } },
  "textBoxes": [ { "id": 1, "role": "value", "placed": "drawing", "show": "short", "editable": { "text": true } } ] }

"seq.thrusters_then_scm": { "name": "Thrusters on, then SCM", "category": "Sequences",
  "types": { "push-button-3-sequence": {
    "states": { "pressed": { "steps": [ "v_power_set_thrusters_on", { "pause": 2 }, { "set": "master_mode.scm" } ] } },
    "text": { "1": "SCM READY" } } } }
```

Three slots: thrusters on, a 2 second pause, then master mode SCM. The sequence widget has no
`data`. Its lasting id, which a bezel button and the bus run it by, is its widget id less a
leading `seq.` (`thrusters_then_scm` here); a widget under any other id keeps that id whole. The push drawing is the same one the plain and latching pushes use.

### The Shield station (a player type)

`player/types.json` adds `x-shield-station`: a panel with slots `total`, `faces`,
`countermeasures` and `power`, and three controls.

```json
"controls": {
  "gimbals": { "states": { "rest": { "action": null }, "fire": { "action": true } } },
  "stagger": { "states": { "rest": { "action": null }, "fire": { "action": true } } },
  "power":   { "slot": "power", "latch": true,
               "states": { "off": { "is": "off", "action": true }, "on": { "is": "on", "action": true } } } }
```

Its drawing's press areas each name one control and `next`. Box 2 uses the player's own font,
`x-stencil`, from `player/themes.json`. Boxes 3 and 4 show `control.gimbals.label` and
`control.stagger.label`, so the words on each key follow the action it is given. The widget,
`player/widgets/shield-station.json`, assigns the two key actions and lets the power control take
the shields switch's own on and off. `player/actions.json` gives the gimbals action the short word
GIMBAL, and that entry shows as repaired. Out of the seat the power key greys while the readings
keep showing.

### The MFD (a player type)

`x-mfd` rings a screen with ten buttons, each a latching control on its own optional switch slot
(`s_l1` to `s_r5`). Each button lights from `control.<c>.lit`, and its row on the screen shows the
slot's short word through a text box the drawing places. The widget
(`player/widgets/mfd.json`) names ten settings and assigns nothing: each control takes its
switch's own on and off, or its toggle where the switch has no separate actions.

## 7. Debug logging

A setting, off by default (Settings, All tabs, Debug logging). While it is on, Hardpoint writes one
plain text line to `hardpoint-debug.log` in your settings folder (`%APPDATA%\Hardpoint\hardpoint-debug.log`
on Windows, `$XDG_CONFIG_HOME/hardpoint/hardpoint-debug.log` on Linux) for each of these:

- every action a page triggers, with the widget, type and state it came from;
- what was sent to the game, and the game's reply (`ok`, or its refusal);
- a press Hardpoint refused before the game saw it (not seated, the hold let go early), with the
  reason;
- every data read: the telemetry path and the value, or `nothing`.

The file rolls over to `hardpoint-debug.log.1` at 2 MiB. It stays on your PC: nothing goes to the
fleet, the relay or a companion, it holds no passphrase or key, and a companion cannot turn it on.
An action not in actions.json is sent as written, so its `sent` line names it and the game's reply
says whether the game knew it.
