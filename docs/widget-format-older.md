# Older widget formats

Hardpoint 0.4.2 reads widget format 3 only ([widget-format-v3.md](widget-format-v3.md)).

- **Format 1** (test builds before 0.4.2): one `widget.json` per folder that named its own binds
  and sends.
- **Format 2** (test builds before 0.4.2): a widget with looks as children, press types and a
  `definitions` node.

Hardpoint's own files were converted once by `tools/convert-format3.py`, which also converts a
player's format 1 or 2 file (a format 1 widget folder too), a player's `sequences.json` and a theme
saved by the old theme editor. It ships beside the exe as `shipped/tools/convert-format3.py` and
needs Python 3.
A format 2 file left in your folder is not read; the load report names it, with the way to convert
it. Saved boards keep opening: retire rows map format 2 look ids to format 3 type ids.

The full texts of the older formats are in the git history (`docs/widget-format-v1.md` and
`docs/widget-format-v2.md` before 0.4.2).
