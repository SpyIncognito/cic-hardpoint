# Format 3 samples, revision 2 (spec revision 5)

Five sample widgets, for a read before the loader is built. They are made by mk_samples.py in this folder, a first draft of the conversion script.

## What changed from revision 1

1. **Presses name states.** The rocker's press areas are `left` and `right` and send nothing themselves; each side sends its state's assignment. The side words are text boxes 2 and 3, which show `state.left.label` and `state.right.label` by default. The lit side comes from `state.<side>.on`. So swapping left and right in master-mode.json swaps both the send and the words. The positions loop (`pressEach` over `slot.positions`) is gone.
2. **One text system.**
   - Push: the cap word is text box 1, which the drawing places (`text.1` in place of `slot.word`). There is no second label box.
   - Rocker: the title is box 1; the side words are boxes 2 and 3.
   - Readout: the title is box 1 and the value is box 2.
   - Body panel: the title is box 1, and the row names (HP, HR, BODY T) are boxes 2 to 4.
   - The only drawn text left is live: the rocker's status line and the Body panel's values.
3. **Shared drawings.** `drawings` in types.json holds push, rocker, readout and body-figure once each. The three push types and the two rockers name them with `use`. The orientation is an option the type sets.
4. **Catalog keys copied whole** from values.json, states.json and actions.json as they were before format 3. The script asserts that no key changed. Only `inSeat` is added, from `vehicle`, or for a state with no `vehicle` key, from a `vehicle.` path. A printout of every converted key comes with the full conversion.
5. **Review points kept:**
   - The push keeps its press area.
   - The sequence widget has no `data`.
   - `optionsOffered` stays on the drawing, and the set values go on the type.
   - The page says that a left-aligned `placement_center` is the left edge.
   - Heart rate keeps `pulse-strip` as its default. That type is not in this sample.

## Still to settle in the build

- `actor.life` is an app value, not a catalog entry, so it is not in actions.json.
- The engine provides `state.<name>.on`, `.waiting`, `.can` and `.label`, and `text.<id>` (spec section 2).
- These five files, with their real paths, are the first loader test.

## Changes in this copy (tests/fixtures)

The engine tests read this copy of the samples, with these changes (the first three the spec asks for, which revision 2 of the samples predates):
- title boxes show `label`, and push caps show `short` (spec section 2, Text shown by default);
- the Shield station drawing names its count lets `decoy` and `noise`, which its text layers read (the sample named them `gimbals` and `stagger`, so the drawing did not load);
- the MFD drawing's row step is `rowStep`, since `step` is the engine's own name for a press's timed step;
- the MFD's readout names (the middle column) fit a quarter of the screen's width, so a long name such as GRAVITY COMPENSATION no longer runs into its ON or OFF.
