"use strict";
// The shipped catalog as the core reads it from pages/format3/actions.json (sc-core format3.rs):
// values, switches, modes and lists by their data kind, each with its id, and the actions, each
// with its name and its game category as `category`. A switch that names a value `kind` is a value
// too.
const fs = require("node:fs");
const path = require("node:path");

const FILE = JSON.parse(fs.readFileSync(path.join(__dirname, "../../pages/format3/actions.json"), "utf8"));
const VALUE_KINDS = new Set(["number", "flag", "text", "state"]);
const data = (keep) => Object.entries(FILE.data).filter(([, e]) => keep(e)).map(([id, e]) => ({ id, ...e }));

module.exports = {
  file: FILE,
  values: data((e) => VALUE_KINDS.has(e.dataKind) || (e.dataKind === "switch" && "kind" in e)),
  toggles: data((e) => e.dataKind === "switch"),
  modes: data((e) => e.dataKind === "mode"),
  lists: data((e) => e.dataKind === "list"),
  actions: Object.entries(FILE.actions).map(([name, a]) => ({ name, ...a, category: a.gameCategory })),
};
