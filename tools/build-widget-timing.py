#!/usr/bin/env python3
"""Builds the owner's widget timing page: one HTML file with the engine, the built-in widget files
and the fonts inlined, so it runs from disk with no network.

Usage: tools/build-widget-timing.py OUT.html [board]
board: "owner" (default), the owner's 20-widget board, or "slice4", a 32-widget stress board with
push buttons, rockers and the x-ray body, which the 8 ms rule does not apply to
"""
import base64
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGES = ROOT / "pages"
# Each board: [widget file, how many, width, height] in cells.
BOARDS = {
    "owner": [["pulse", 10, 4, 3], ["heading-tape", 6, 8, 2], ["combat-shields", 4, 6, 6]],
    "slice4": [["pulse", 4, 4, 3], ["heading-tape", 2, 8, 2], ["combat-shields", 2, 6, 6], ["push-round", 4, 2, 2],
               ["push-square-lock", 4, 2, 2], ["push-wide", 2, 4, 2], ["nav-scm-rocker", 3, 3, 2], ["rocker-qtm-scan-flt", 2, 3, 2],
               ["rocker-thrusters", 2, 2, 3], ["body-xray", 2, 6, 8], ["session", 1, 4, 3], ["shield-face-bars", 2, 6, 3]],
}


def font(weight):
    path = PAGES / "vendor" / "barlow-semi-condensed" / f"barlow-semi-condensed-latin-{weight}-normal.woff2"
    return base64.b64encode(path.read_bytes()).decode()


def script(path):
    # A "</script" inside the code would end the inline element early.
    return path.read_text().replace("</script", "<\\/script")


def main():
    if len(sys.argv) not in (2, 3) or (len(sys.argv) == 3 and sys.argv[2] not in BOARDS):
        sys.exit(__doc__.strip())
    board = BOARDS[sys.argv[2] if len(sys.argv) == 3 else "owner"]
    commit = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    defs = {name: json.loads((PAGES / "widgets" / f"{name}.json").read_text()) for name, *_ in board}
    files = {f for d in defs.values() for f in (d.get("images") or {}).values()}
    images = {f: f"data:image/{pathlib.Path(f).suffix[1:]};base64,{base64.b64encode((PAGES / 'widgets' / 'images' / f).read_bytes()).decode()}" for f in sorted(files)}
    fills = {
        "FONT500": font(500),
        "FONT600": font(600),
        "GAUGES": script(PAGES / "gauges.js"),
        "ENGINE": script(PAGES / "widget-engine.js"),
        "DEFS": json.dumps(defs, separators=(",", ":")).replace("</", "<\\/"),
        "SET": json.dumps(board),
        "COUNT": str(sum(n for _, n, *_ in board)),
        "IMAGES": json.dumps(images),
        "SECONDS": "20",
        "COMMIT": commit,
    }
    page = (ROOT / "tools" / "widget-timing.template.html").read_text()
    for key, value in fills.items():
        page = page.replace("{{" + key + "}}", value)
    if "{{" in page:
        sys.exit("a placeholder was left unfilled")
    pathlib.Path(sys.argv[1]).write_text(page)
    print(f"{sys.argv[1]}: built from {commit}, {len(page)} bytes")


if __name__ == "__main__":
    main()
