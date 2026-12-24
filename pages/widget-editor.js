// Duplicate and edit a widget file, with a live preview. The preview plays a made-up recording
// built here from the widget's own binds; it never reads the game's values and never sends a
// press. Saving goes through the service, which checks the file exactly as one on disk.
(function (root, factory) {
  const api = factory(root.HP_GAUGES || (typeof require === "function" ? require("./gauges.js") : undefined));
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_WEDIT = api;
})(typeof self !== "undefined" ? self : this, function (G) {
  "use strict";

  // The service's own cap on a widget.json (widgets/mod.rs MAX_FILE_BYTES).
  const MAX_TEXT = 256 * 1024;
  const PINS = [
    ["play", "Play"], ["nodata", "No data"], ["low", "Low"], ["mid", "Middle"], ["high", "High"],
    ["on", "On"], ["off", "Off"], ["moving", "Moving"],
  ];
  // One cycle of the made-up recording, in seconds.
  const CYCLE = 8;
  const own = (o, k) => o !== null && typeof o === "object" && Object.prototype.hasOwnProperty.call(o, k);
  const tri = (p) => (p < 0.5 ? p * 2 : 2 - p * 2);

  /** The made-up value record for a value id at fraction f, as the service's values push carries it. */
  function valueRecord(id, f, on) {
    const s = G && own(G.SCALES, id) ? G.SCALES[id] : null;
    const r = { fraction: f, on, lamp: f > 0.9 ? "major" : f > 0.75 ? "minor" : on ? "on" : "off" };
    if (s) {
      const x = s.min + f * (s.max - s.min);
      const d = s.d || 0;
      r.text = `${x.toFixed(d)}${s.unit ? ` ${s.unit}` : ""}`;
      r.tone = G.dial ? G.dial(id, x).tone || "ok" : "ok";
    } else {
      // No scale known: a plain 0 to 100, which reads as a number and as text alike.
      r.text = String(Math.round(f * 100));
      r.tone = "ok";
    }
    return r;
  }

  /**
   * A frame of the made-up recording for a compiled widget: its binds only. `pin` holds one state
   * (nodata, low, mid, high, on, off, moving) or plays them in turn ("play"); `positions(modeId)`
   * names a mode's positions. Never the game's values.
   */
  function synthetic(widget, pin, t, positions = () => []) {
    const vals = { values: Object.create(null), modes: Object.create(null), shieldFaces: [], weapons: { countermeasures: [] } };
    if (pin === "nodata") return { values: vals.values, modes: vals.modes };
    const f = pin === "low" ? 0.08 : pin === "mid" ? 0.5 : pin === "high" ? 0.96 : tri((t / CYCLE) % 1);
    const on = pin === "on" ? true : pin === "off" ? false : pin === "play" ? Math.floor(t / 3) % 2 === 0 : f >= 0.5;
    for (const b of widget.binds) {
      if (b.value) vals.values[b.value] = valueRecord(b.value, f, on);
      else if (b.mode) {
        const names = positions(b.mode);
        const list = names.length ? names : ["on", "off"];
        const i = pin === "on" && list.includes("on") ? list.indexOf("on") : pin === "off" && list.includes("off") ? list.indexOf("off") : Math.floor(t / 3) % list.length;
        const position = list[i];
        vals.modes[b.mode] = {
          freshness: "fresh", position, rawText: position.toUpperCase(),
          spooled: pin !== "moving", movingTo: pin === "moving" ? list[(i + 1) % list.length] : undefined,
        };
      } else if (b.list === "shieldFaces") vals.shieldFaces = [1, 0.8, 0.55, 0.3].map((k) => ({ fraction: Math.min(1, f * k + (1 - k) * 0.2) }));
      else if (b.list === "countermeasures") vals.weapons.countermeasures = [{ type: "decoy", amount: Math.round(f * 24) }, { type: "noise", amount: Math.round(f * 8) }];
    }
    return vals;
  }

  /**
   * The editor's text as a widget the page can draw. A file names its icon files; the service
   * turns them into geometry, so the preview borrows the geometry of the widget it was copied
   * from, icon by icon; with `fill`, a text with no icons at all takes the original's (a copy made
   * before the service can copy icon files). Returns { def, widget } or { errors: [{ key, reason }] }.
   */
  function prepare(text, iconsFrom, engine, fill = false) {
    if (typeof text !== "string" || text.length > MAX_TEXT) return { errors: [{ key: "file", reason: `larger than ${MAX_TEXT / 1024} KiB` }] };
    let def;
    try {
      def = JSON.parse(text);
    } catch (e) {
      return { errors: [{ key: "file", reason: `not JSON: ${String(e.message).slice(0, 120)}` }] };
    }
    const isFile = def && typeof def === "object" && !Array.isArray(def);
    if (isFile && fill && !own(def, "icons") && iconsFrom && Object.keys(iconsFrom).length) def = { ...def, icons: iconsFrom };
    else if (isFile && own(def, "icons") && def.icons && typeof def.icons === "object") {
      const icons = {};
      for (const name of Object.keys(def.icons)) {
        const states = def.icons[name];
        if (!states || typeof states !== "object") { icons[name] = states; continue; }
        icons[name] = {};
        for (const st of Object.keys(states)) {
          const borrowed = typeof states[st] === "string" && iconsFrom && own(iconsFrom, name) && own(iconsFrom[name], st) ? iconsFrom[name][st] : states[st];
          icons[name][st] = borrowed;
        }
      }
      def = { ...def, icons };
    }
    const c = engine.compile(def);
    return c.widget ? { def, widget: c.widget } : { errors: c.errors };
  }

  /** A copy of a widget's file for the editor: a new id, and where it came from. */
  function copyText(raw, sourceText, newId) {
    const base = sourceText ? JSON.parse(sourceText) : raw;
    const out = {};
    for (const [k, v] of Object.entries(base)) {
      if (k === "id") out.id = newId;
      else if (k !== "copiedFrom") out[k] = v;
      if (k === "id") out.copiedFrom = { id: base.id, version: typeof base.version === "string" ? base.version : "" };
    }
    // Without the service's copy of the file, the geometry stands in for the icon files.
    if (!sourceText && out.icons) delete out.icons;
    return JSON.stringify(out, null, 2);
  }

  /** A free id for a copy: id-copy, id-copy-2, ... */
  function freeId(id, taken) {
    const stem = `${id}`.slice(0, 33);
    for (let n = 1; n < 1000; n++) {
      const c = n === 1 ? `${stem}-copy` : `${stem}-copy-${n}`;
      if (!taken.has(c)) return c;
    }
    return `${stem}-new`;
  }

  /**
   * The editor's line after a save. `r.copied` names a copy the service has already made from the
   * original when the save of your text into it failed: the copy is there, without your changes.
   */
  function saveMessage(r) {
    if (r && r.ok) return "Saved. The service checked it as a file on disk.";
    const errs = (r && r.errors) || [];
    const why = errs.length ? errs.slice(0, 3).map((e) => `${e.key || e.file}: ${e.reason}`).join("; ") : (r && r.message) || "the service refused it";
    if (r && r.copied) return `The copy "${r.copied}" was made, but without your changes. Not saved: ${why}`;
    return `Not saved: ${why}`;
  }

  // ------------------------------------------------------------ the editor on the page

  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }

  /**
   * Opens the editor. `o`: title; text (the file to edit); iconsFrom (icon geometry to preview
   * with); taken (ids already in use, so a copy gets a new one); copy (true for a new copy);
   * fillIcons (the text leaves the icons out: preview with iconsFrom); borrowed (say the icons and
   * pictures shown are the original's); engine (HP_WIDGETS); tileBox(size) -> [W, H] px; layout(size) -> the engine's layout;
   * positions(modeId); mount(widget, host) in place of engine.mount (the page's, with pictures);
   * onPictures(fn) -> unsubscribe, to mount again once pictures arrive; host (the mount host:
   * icon, titlePre, labelStep, fit); save(text) -> a Promise of { ok, errors, message, copied }, or null
   * while the service cannot save; onClose().
   */
  function open(o) {
    const box = el("div", "overlay wedit");
    box.id = "wedit";
    const head = el("h3", "", o.title);
    const body = el("div", "wedit-body");
    const left = el("div", "wedit-src");
    const area = el("textarea", "wedit-text");
    area.spellcheck = false;
    area.value = o.text;
    area.setAttribute("aria-label", "The widget file");
    left.append(area);
    const right = el("div", "wedit-side");
    const stage = el("div", "wedit-stage");
    const tile = el("div", "wedit-tile");
    const err = el("div", "wedit-err");
    err.hidden = true;
    stage.append(tile, err);
    const pins = el("div", "row wedit-pins");
    for (const [id, label] of PINS) {
      const b = el("button", "btn", label);
      b.type = "button";
      b.dataset.pin = id;
      pins.append(b);
    }
    const note = el("p", "note", "The preview plays a made-up recording: nothing in it comes from the game, and a press here sends nothing.");
    right.append(stage, pins, note);
    body.append(left, right);
    const foot = el("div", "row");
    const status = el("p", "note wedit-status");
    const saveBtn = el("button", "btn primary", o.copy ? "Save copy" : "Save");
    saveBtn.type = "button";
    if (!o.save) {
      saveBtn.disabled = true;
      saveBtn.title = "Saving needs the widget's file from the service, which did not come";
    }
    const close = el("button", "btn", "Close");
    close.type = "button";
    close.dataset.do = "close";
    foot.append(saveBtn, close);
    box.append(head, body, status, foot);
    document.body.append(box);
    if (o.borrowed) status.textContent = "The icons and pictures shown are the original's, until the service can copy their files.";

    let pin = "play", view = null, current = null, timer = 0, edit = 0;
    const t0 = performance.now() / 1000;
    const setPin = (id) => {
      pin = id;
      for (const b of pins.querySelectorAll("[data-pin]")) b.classList.toggle("on", b.dataset.pin === id);
      tick();
    };
    function tick() {
      if (!view || !current) return;
      const size = current.widget.size;
      // The engine stops a widget that throws while drawing on its own tile; this guards the rest.
      try {
        view.update(synthetic(current.widget, pin, performance.now() / 1000 - t0, o.positions), o.layout(size));
      } catch (e) { previewFailed(e); }
    }
    function previewFailed(e) {
      current = null;
      showErrors([{ key: "preview", reason: `stopped: ${String((e && e.message) || e).slice(0, 200)}` }]);
    }
    function showErrors(errors) {
      if (view) { view.destroy(); view = null; }
      tile.replaceChildren();
      err.hidden = false;
      err.replaceChildren(...errors.slice(0, 4).map((e) => el("div", "", `${e.key}: ${e.reason}`)));
    }
    function rebuild() {
      const p = prepare(area.value, o.iconsFrom, o.engine, o.fillIcons);
      let errors = p.errors;
      if (!errors && o.copy && o.taken.has(p.def.id)) errors = [{ key: "id", reason: `"${p.def.id}" is already a widget; a copy needs an id of its own` }];
      if (errors) { current = null; showErrors(errors); saveBtn.dataset.bad = "1"; return; }
      delete saveBtn.dataset.bad;
      err.hidden = true;
      current = p;
      if (view) { view.destroy(); view = null; }
      const [W, H] = o.tileBox(p.widget.size);
      Object.assign(tile.style, { width: `${W}px`, height: `${H}px` });
      try {
        view = (o.mount || o.engine.mount)(p.widget, { ...o.host, enabled: () => false, holds: () => false, send() {}, describe: () => "Preview: a press here sends nothing", firstDraw: null, stopped: null });
        tile.replaceChildren(view.el);
      } catch (e) { return previewFailed(e); }
      fitStage();
      tick();
    }
    // The tile is laid out at the board's own size, then scaled up to fill the stage for reading.
    function fitStage() {
      if (!current) return;
      const W = parseFloat(tile.style.width), H = parseFloat(tile.style.height);
      const k = Math.max(1, Math.min((stage.clientWidth - 32) / W, (stage.clientHeight - 32) / H, 4));
      tile.style.transform = `scale(${k.toFixed(3)})`;
    }
    const unwatch = o.onPictures ? o.onPictures(rebuild) : () => {};
    const resize = new ResizeObserver(fitStage);
    resize.observe(stage);
    area.addEventListener("input", () => {
      clearTimeout(edit);
      edit = setTimeout(rebuild, 300);
    });
    pins.addEventListener("click", (e) => {
      const b = e.target.closest("[data-pin]");
      if (b) setPin(b.dataset.pin);
    });
    saveBtn.addEventListener("click", async () => {
      if (!o.save || saveBtn.dataset.bad) { status.textContent = saveBtn.dataset.bad ? "Fix the errors first." : ""; return; }
      saveBtn.disabled = true;
      status.textContent = "Saving...";
      const r = await o.save(area.value).catch((e) => ({ ok: false, message: String(e) }));
      saveBtn.disabled = false;
      status.textContent = saveMessage(r);
    });
    function destroy() {
      clearInterval(timer);
      clearTimeout(edit);
      resize.disconnect();
      unwatch();
      if (view) view.destroy();
      box.remove();
      if (o.onClose) o.onClose();
    }
    close.addEventListener("click", destroy);
    timer = setInterval(() => { if (pin === "play" || pin === "moving") tick(); }, 100);
    setPin("play");
    rebuild();
    return { el: box, close: destroy, rebuild, setPin, get view() { return view; } };
  }

  const CSS = `
    #wedit { left: 16px; right: 16px; top: 16px; bottom: 16px; display: flex; flex-direction: column; min-height: 0; z-index: 25; }
    body:not(.kiosk) #wedit { top: calc(var(--bar-h) + 8px); }
    #wedit .wedit-body { flex: 1 1 auto; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 12px; }
    #wedit .wedit-src { min-height: 0; display: flex; }
    #wedit .wedit-text { flex: 1 1 auto; min-height: 0; resize: none; font: 12px/1.4 ui-monospace, Consolas, monospace; background: var(--bg); color: var(--fg); border: 1px solid var(--line); border-radius: var(--radius); padding: 8px; tab-size: 2; }
    #wedit .wedit-side { min-height: 0; min-width: 0; display: flex; flex-direction: column; overflow: auto; }
    #wedit .wedit-stage { flex: 1 1 auto; min-height: 120px; display: flex; align-items: center; justify-content: center; background: var(--bg); border: 1px solid var(--line); border-radius: var(--radius); overflow: hidden; padding: 12px; }
    #wedit .wedit-tile { position: relative; flex: none; container-type: size; overflow: hidden; transform-origin: center; }
    #wedit .wedit-err { color: var(--m-bad-fg); font-size: 13px; text-align: center; overflow-wrap: anywhere; }
    #wedit .wedit-pins .btn.on { border-color: var(--accent); color: var(--accent); }
    #wedit .wedit-status { min-height: 1.3em; }
  `;
  if (typeof document !== "undefined") {
    const style = document.createElement("style");
    style.textContent = CSS;
    document.head.appendChild(style);
  }

  return { synthetic, prepare, copyText, freeId, saveMessage, open, PINS, MAX_TEXT };
});
