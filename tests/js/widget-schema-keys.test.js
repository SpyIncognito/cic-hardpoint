"use strict";
// The service refuses a key the schema does not list (crates/sc-service/src/widgets/keys.rs);
// the same walk here, so a built-in file and the schema never drift apart unnoticed.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const schema = require("../../pages/widget-format-v1.schema.json");
const dir = path.join(__dirname, "../../pages/widgets");

function resolve(s) {
  for (let i = 0; i < 8 && s && s.$ref; i++) s = schema.$defs[s.$ref.replace("#/$defs/", "")];
  return s && s.$ref ? undefined : s;
}
function matches(v, s) {
  const type = { object: () => v && typeof v === "object" && !Array.isArray(v), array: () => Array.isArray(v), string: () => typeof v === "string", number: () => typeof v === "number", integer: () => Number.isInteger(v), boolean: () => typeof v === "boolean" };
  const typeFits = s.type === undefined || (type[s.type] ? type[s.type]() : false);
  if (!typeFits || !(v && typeof v === "object" && !Array.isArray(v))) return typeFits;
  const required = (s.required || []).every((k) => k in v);
  const fixed = Object.entries(s.properties || {}).every(([k, p]) => !(k in v) || ((p.const === undefined || JSON.stringify(p.const) === JSON.stringify(v[k])) && (!p.enum || p.enum.some((e) => JSON.stringify(e) === JSON.stringify(v[k])))));
  return required && fixed;
}
function walk(v, s, at, out) {
  s = resolve(s);
  if (!s) return;
  for (const b of s.allOf || []) walk(v, b, at, out);
  for (const key of ["oneOf", "anyOf"]) {
    const chosen = (s[key] || []).map(resolve).find((b) => b && matches(v, b));
    if (chosen) walk(v, chosen, at, out);
  }
  if (v && typeof v === "object" && !Array.isArray(v)) {
    for (const [k, child] of Object.entries(v)) {
      const p = at ? `${at}.${k}` : k;
      const sub = s.properties && s.properties[k];
      if (sub) walk(child, sub, p, out);
      else if (s.additionalProperties === false) out.push(p);
      else if (s.additionalProperties && typeof s.additionalProperties === "object") walk(child, s.additionalProperties, p, out);
    }
  } else if (Array.isArray(v) && s.items) v.forEach((item, i) => walk(item, s.items, `${at}[${i}]`, out));
}

test("every built-in widget file has only keys the schema lists", () => {
  for (const f of fs.readdirSync(dir).filter((n) => n.endsWith(".json"))) {
    const doc = JSON.parse(fs.readFileSync(path.join(dir, f), "utf8"));
    // Format 2 files are checked by the service's loader and tests/js/widget-format2.test.js.
    if (doc.format === 2) continue;
    const out = [];
    walk(doc, schema, "", out);
    assert.deepEqual(out, [], f);
  }
});
