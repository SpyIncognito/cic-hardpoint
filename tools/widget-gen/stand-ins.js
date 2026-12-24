// Writes pages/widgets/looks-native.json: the app's own looks for one value, switch, mode or
// action (readout, bar, lamp, the switches, the selector, the action buttons) as shared format 2
// looks, from their format 1 stand-ins in the folder given:
//   node tools/widget-gen/stand-ins.js <folder of <look>/widget.json>
const fs = require("node:fs");
const path = require("node:path");
const { convert } = require("./to-format2.js");

const NAMES = {
  slot_value: "slot.value", slot_text: "slot.text", slot_tone: "slot.tone", slot_fraction: "slot.fraction",
  slot_movingTo: "slot.movingTo", slot_spooled: "slot.spooled", slot_label: "slot.label", slot_unit: "slot.unit",
  slot_word: "slot.word",
  slot_p0: "at(slot.positions, 0, 'name')", slot_p1: "at(slot.positions, 1, 'name')",
  slot_l0: "upper(at(slot.positions, 0, 'label'))", slot_l1: "upper(at(slot.positions, 1, 'label'))",
};
const SWITCH = { fits: ["switch"], needs: { settable: 2, reported: true } };
const LOOKS = {
  readout: { fits: ["number", "text", "state", "flag", "switch", "mode"] },
  bar: { fits: ["number"], options: { scale: { kind: "range", label: "Scale" } } },
  lamp: { fits: ["flag", "state", "switch"] },
  button: SWITCH,
  "light-switch": SWITCH,
  lever: SWITCH,
  selector: { fits: ["mode"], needs: { settable: 2, reported: true } },
  "action-button": { fits: ["action", "switch", "mode"] },
  "atc-framed": { fits: ["action"] },
  "atc-teal": { fits: ["action"] },
  "atc-line": { fits: ["action"] },
};

function sendOf(s) {
  if (s.action === "slot_action") return { slot: "action" };
  if (s.action === "slot_toggle") return { toggle: true };
  if (s.action === "slot_next") return { next: true };
  if (s.state === "slot") return { set: s.position };
  throw new Error(`no format 2 send for ${JSON.stringify(s)}`);
}

const dir = process.argv[2];
const looks = {};
for (const [id, fields] of Object.entries(LOOKS)) {
  const def = JSON.parse(fs.readFileSync(path.join(dir, id, "widget.json"), "utf8"));
  const sends = Object.fromEntries((def.press || []).map((p) => [p.id, p.send]));
  const look = convert(def, NAMES, fields);
  for (const k of Object.keys(look.let || {})) if (k.startsWith("slot_")) delete look.let[k];
  for (const P of look.press || []) P.send = sendOf(sends[P.id]);
  looks[id] = look;
}
const out = path.join(__dirname, "../../pages/widgets/looks-native.json");
fs.writeFileSync(out, `${JSON.stringify({ format: 2, definitions: { looks } }, null, 2)}\n`);
console.log(Object.keys(looks).join(" "));
