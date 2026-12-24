// Turns a format 1 widget file into a format 2 look: its binds become the slot's names, and its
// presses send what the slot says, never an action id. Used once per converted file, from the
// repo root:
//   node tools/widget-gen/to-format2.js <file.json> '<names as JSON>' '<look fields as JSON>'
// names maps a format 1 name to its slot formula ({"bpm": "slot.value"}); look fields give fits,
// needs and the like. Prints the look.
const fs = require("node:fs");

const DROP = new Set(["$schema", "format", "id", "version", "copiedFrom", "binds", "images"]);
// Names, not formulas: an icon's name (one, or one per state) is never renamed.
const KEEP = new Set(["type", "id", "name", "anchor", "icon", "file"]);

/** Renames the bound names in one formula, never inside a quoted word. */
function rename(src, names) {
  return src
    .split(/('[^']*')/)
    .map((part) => (part.startsWith("'") ? part : part.replace(/(?<![\w.-])([A-Za-z_]\w*)(?![\w(-])/g, (m) => (Object.hasOwn(names, m) ? `(${names[m]})` : m))))
    .join("")
    .replace(/\((slot\.\w+|live)\)/g, "$1");
}

function walk(x, names, key) {
  if (KEEP.has(key)) return x;
  if (typeof x === "string") return rename(x, names);
  if (Array.isArray(x)) return x.map((v) => walk(v, names, key));
  if (x && typeof x === "object") {
    const out = {};
    for (const [k, v] of Object.entries(x)) out[k] = k === "send" || k === "tables" ? v : walk(v, names, k);
    return out;
  }
  return x;
}

function convert(def, names, fields, sends) {
  const look = { name: def.name, tip: def.tip, ...fields, size: [def.size.w, def.size.h] };
  for (const [k, v] of Object.entries(def)) {
    if (DROP.has(k) || k === "name" || k === "tip" || k === "size") continue;
    look[k] = walk(v, names, k);
  }
  for (const P of look.press || []) {
    const s = P.send;
    if (s && s.position !== undefined) P.send = { set: s.position };
    else if (s && s.action !== undefined) P.send = sends && sends[P.id] ? sends[P.id] : { slot: "action" };
  }
  return look;
}

module.exports = { convert, rename };

if (require.main === module) {
  const [file, names, fields] = process.argv.slice(2);
  const def = JSON.parse(fs.readFileSync(file, "utf8"));
  process.stdout.write(`${JSON.stringify(convert(def, JSON.parse(names || "{}"), JSON.parse(fields || "{}")), null, 2)}\n`);
}
