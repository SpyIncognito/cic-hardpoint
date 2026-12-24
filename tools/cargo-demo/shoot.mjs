// Screenshots of the Cargo and Map tabs on a demo replay: the Ling hauling contract of the LIVE
// 5.0.0 hauling test, plus a Tungsten offer and a Copper run typed in. Demo data only.
//
//   node tools/cargo-demo/shoot.mjs <stage> <port> <out-dir>
//
// Run hardpoint-service with `--replay tools/cargo-demo/<stage>.jsonl --port <port>` and a fresh
// settings folder first; the stages (levski, port-tressler, drake, rookie, new-babbage, in that
// order) build on each other's ledger in that folder. drake has no replay of its own: it runs on
// port-tressler.jsonl. modules runs on its own fresh folder with galaxy.jsonl: the Galaxy's cargo
// module, the grid settings, the Retaliator and a ship with no unload order. CHROME names a headless Chrome; each shot is taken at 1440x900,
// 1440x960 (Surface) and 1280x800, or at SIZES (a JSON list of [width, height]). Chrome is
// started for one stage and closed after it.
import { spawn } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [stage, port, out] = process.argv.slice(2);
const SIZES = process.env.SIZES ? JSON.parse(process.env.SIZES) : [[1440, 900], [1440, 960], [1280, 800]];
const DEBUG = 9300 + Math.floor(Math.random() * 500);
const here = new URL(".", import.meta.url).pathname;
const LING_PAGE = readFileSync(join(here, "../../crates/sc-cargo/tests/fixtures/ling-contract-page.txt"), "utf8");
const TUNGSTEN = readFileSync(join(here, "../../crates/sc-cargo/tests/fixtures/tungsten-offer.txt"), "utf8");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const chrome = spawn(process.env.CHROME, ["--no-sandbox", "--hide-scrollbars", `--remote-debugging-port=${DEBUG}`, "--window-size=1440,900", "about:blank"], { stdio: "ignore" });
let ws, nextId = 1;
const waiting = new Map();
function cdp(method, params = {}) {
  const id = nextId++;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
}
async function js(expr) {
  const r = await cdp("Runtime.evaluate", { expression: `(async () => { ${expr} })()`, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(`${expr.slice(0, 80)}: ${JSON.stringify(r.exceptionDetails).slice(0, 400)}`);
  return r.result.value;
}
// `focus`: a selector scrolled into view at each size, for a part a narrow layout pushes down.
async function shot(name, focus) {
  for (const [w, h] of SIZES) {
    await cdp("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
    await sleep(500);
    if (focus && w < 720) await js(`const e = document.querySelector(${JSON.stringify(focus)}); if (e) e.scrollIntoView({ block: "start" }); await wait(200);`);
    const { data } = await cdp("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(out, `${name}-${w}x${h}.png`), Buffer.from(data, "base64"));
  }
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(200);
  console.log("shot", name);
}

// In the page: a promise around the dashboard's own send, and the tab switch by its button.
const PRELUDE = `
  window.call = (msg) => new Promise((r) => send(msg, (res) => r(res)));
  window.tab = (id) => { document.querySelector('[data-tab="' + id + '"]').click(); };
  window.click = (sel) => { const e = document.querySelector(sel); if (!e) throw new Error('no ' + sel); e.click(); };
  window.wait = (ms) => new Promise((r) => setTimeout(r, ms));
  window.paste = (text) => { const dt = new DataTransfer(); dt.setData('text/plain', text); document.getElementById('cg-snipzone').dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true })); };
  window.cv = () => HP_CARGO.view();
  window.entryOf = (letter) => cv().entries.find((e) => e.letter === letter);
  window.addPage = async (text, title, fix) => {
    const read = await call({ type: 'contract.parseText', text });
    const items = read.read.page.items;
    const m = await call({ type: 'cargo.match', texts: items.flatMap((i) => [i.pickup, i.destination]) });
    return call({ type: 'cargo.add', title, largest: read.read.page.largest_box, source: 'page', total: items.length,
      items: items.map((i, n) => ({ commodity: i.commodity, scu: i.total || fix, pickup: m.places[2 * n].place, destination: m.places[2 * n + 1].place })) });
  };
  window.pickModule = (slot, option) => { const s = document.querySelector('#cg-mods select[data-slot="' + slot + '"]'); s.value = option; s.dispatchEvent(new Event('change', { bubbles: true })); };
  window.boxes = async (letter, item, size, n) => { const e = entryOf(letter); for (let i = 0; i < n; i++) await call({ type: 'cargo.box.add', entry: e.id, item, size }); };
`;

// A Galaxy with its cargo module and three typed-in contracts, one per delivery stop on the
// route, each with this many 16 SCU boxes: where auto-place puts each stop by the unload order.
async function galaxyLoad(name, counts) {
  await js(`tab('@cargo'); await wait(900); await call({ type: 'cargo.setting', firstRunSeen: true });
    const p = await call({ type: 'cargo.places' });
    const id = (n) => p.places.find((x) => x.name === n).id;
    const runs = [['Copper', 'NB Int. Spaceport'], ['Iron', 'Sakura Sun Goldenrod Workcenter'], ['Tin', 'Greycat Stanton IV Production Complex-A']];
    const counts = ${JSON.stringify(counts)};
    for (let i = 0; i < 3; i++) {
      const r = await call({ type: 'cargo.add', title: runs[i][0] + ' to ' + runs[i][1], source: 'hand', items: [{ commodity: runs[i][0], scu: counts[i] * 16, pickup: id('Port Tressler'), destination: id(runs[i][1]) }] });
      for (let n = 0; n < counts[i]; n++) await call({ type: 'cargo.box.add', entry: r.entry, item: 0, size: 16 });
    }
    window.pickModule('module', 'cargo'); await wait(600);
    click('#cg-autoplace'); await wait(1500);`);
  await shot(`cargo-galaxy-${name}`);
  // A phone shows one grid at a time: step to the third with the grid picker.
  await cdp("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  await js("for (let i = 0; i < 2; i++) { document.querySelector('#cg-gridpick button[data-gp=\"1\"]').click(); await wait(300); }");
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(out, `cargo-galaxy-${name}-390-third-grid.png`), Buffer.from(data, "base64"));
  await js("for (let i = 0; i < 2; i++) { document.querySelector('#cg-gridpick button[data-gp=\"-1\"]').click(); await wait(200); }");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await js("click('#cg-gridsbtn'); await wait(300);");
  await shot(`cargo-galaxy-${name}-grids`);
}

const STAGES = {
  async levski() {
    await js("tab('@cargo'); await wait(900);");
    await shot("cargo-first-run");
    await js("await call({ type: 'cargo.setting', firstRunSeen: true }); await wait(300);");
    await shot("cargo-empty");
    await js(`await addPage(${JSON.stringify(LING_PAGE)}, cv().entries[0].title);
      await addPage(${JSON.stringify(TUNGSTEN)}, 'Member | Small Haul | from Port Tressler', 5);
      const p = await call({ type: 'cargo.places' });
      const id = (name) => p.places.find((x) => x.name === name).id;
      await call({ type: 'cargo.add', title: 'Copper delivery', source: 'hand', items: [{ commodity: 'Copper', scu: 10, pickup: id('Lorville'), destination: id('Levski') }] });
      await boxes('A', 0, 2, 12); await call({ type: 'cargo.autoplace' }); await wait(500);`);
    await shot("cargo-normal");
    await js("click('#cg-panel [data-act=collapse]'); await wait(400);");
    await shot("cargo-collapsed");
    await js("click('#cg-panel .srow[data-id=\"' + entryOf('A').id + '\"]'); await wait(400);");
    await shot("cargo-expanded");
    await js("document.querySelector('#cg-panel .cards').scrollIntoView(); await wait(200);");
    await shot("cargo-pickups");
    await js("click('#cg-panel [data-act=back]'); await wait(200); click('#cg-panel [data-act=add]'); await wait(400);");
    await shot("cargo-add-empty");
    await js(`paste(${JSON.stringify(TUNGSTEN)}); await wait(900);`);
    await shot("cargo-add-from-page");
    await js("click('#cg-panel [data-act=addtab][data-mode=hand]'); await wait(300); const i = document.querySelector('#cg-panel input[data-search=pickup]'); i.value = 'tress'; i.dispatchEvent(new Event('input')); await wait(300);");
    await shot("cargo-add-by-hand");
    await js("click('#cg-panel [data-act=pickres]'); await wait(300); const d = document.querySelector('#cg-panel input[data-search=dest]'); d.focus(); d.value = 'Hidden Outpost Zeta'; d.dispatchEvent(new Event('input')); d.blur(); await wait(600);");
    await shot("cargo-add-unknown-place");
    await js("click('#cg-panel [data-act=close]'); await wait(200); click('#cg-crewbtn'); await wait(300);");
    await shot("cargo-crew");
    // Demo only: a crew view as a peer-to-peer session would give it, fed to the page.
    await js(`const v = cv(); const me = 'k-me', w1 = 'k-w1', w2 = 'k-w2', w3 = 'k-w3';
      HP_CARGO.onPush({ ...v, crew: { availability: 'ready', problem: null, hint: null, me, using: 'ship1',
        candidates: [{ member: w1, handle: 'Wingmate 1', ready: true }, { member: w2, handle: 'Wingmate 2', ready: true }, { member: w3, handle: 'Wingmate 3', ready: false, note: 'Not connected' }],
        ships: [{ id: 'ship1', name: 'Golem OX', owner: me, ownerHandle: 'You', mine: true,
          crew: [{ member: w1, handle: 'Wingmate 1', ready: true }, { member: w2, handle: 'Wingmate 2', ready: true }],
          entries: [{ owner: w1, handle: 'Wingmate 1', onCrew: true }, { owner: w2, handle: 'Wingmate 2', onCrew: true }] }] } });
      await wait(300);`);
    await shot("cargo-crew-members");
    await js("HP_CARGO.onPush({ ...cv(), crew: null }); await call({ type: 'cargo.get' }).then((r) => HP_CARGO.onPush(r)); click('#cg-crewbtn'); await wait(200); click('#cg-gear'); await wait(300);");
    await shot("cargo-sources");
    await js("click('#cg-gear'); click('#cg-panel [data-act=open]'); await wait(300); click('#cg-panel .route-btn'); await wait(900);");
    await shot("map-route-levski");
  },
  async "port-tressler"() {
    await js("tab('@cargo'); await wait(900); await boxes('A', 1, 2, 6); await boxes('A', 2, 1, 3); await boxes('A', 3, 1, 3); click('#cg-panel .crow[data-id=\"' + entryOf('A').id + '\"]'); await wait(500);");
    await shot("cargo-queue");
    await js("click('.qchip'); await wait(200); const c = document.getElementById('cg-canvas').getBoundingClientRect(); document.getElementById('cg-canvas').dispatchEvent(new MouseEvent('mousemove', { clientX: c.left + c.width * 0.45, clientY: c.top + c.height * 0.5, bubbles: true })); await wait(300);");
    await shot("cargo-place-by-hand");
    await js("HP_CARGO.ui.tool = null; click('#cg-autoplace'); await wait(600);");
    await shot("cargo-loaded-all");
    await js("click('#cg-panel [data-act=back]'); await wait(300); click('#cg-panel [data-act=route]'); await wait(900);");
    await shot("map-route-port-tressler");
    await js("document.querySelector('#mp-map g[style*=pointer]') && [...document.querySelectorAll('#mp-map g')].find((g) => g.querySelector('title') && g.querySelector('title').textContent === 'microTech').dispatchEvent(new MouseEvent('click', { bubbles: true })); await wait(600);");
    await shot("map-planet-microtech");
    await js("click('#mp-close'); await wait(300);");
    await shot("map-steps-closed");
    await js("click('#mp-back'); await wait(400); await wait(200);");
    await shot("cargo-after-route");
  },
  async drake() {
    // The bar in the Drake theme: every tab fits or scrolls cleanly.
    await js("await call({ type: 'dash.setTheme', theme: 'drake' }); await wait(600); tab('@cargo'); await wait(900);");
    await shot("cargo-drake-bar");
    await js("await call({ type: 'dash.setTheme', theme: 'rsi' }); await wait(400);");
  },
  async rookie() {
    // Out of the seat, the last seated ship stays; a contract known from telemetry alone shows
    // how much of it is known, and its missing item is added on its card.
    await js("tab('@cargo'); await wait(900);");
    await shot("cargo-partial-last-seated");
    await js("click('#cg-panel .crow[data-id=\"' + entryOf('D').id + '\"]'); await wait(400); click('#cg-panel [data-act=itemnew]'); await wait(300); const c = document.querySelector('#cg-panel input[data-itemfield=commodity]'); c.focus(); c.value = 'scr'; c.dispatchEvent(new Event('input')); await wait(300);");
    await shot("cargo-add-item");
    await js(`click('#cg-panel [data-act=commpick][data-name=Scrap]'); await wait(200);
      const s = document.querySelector('#cg-panel input[data-itemfield=scu]'); s.value = '7'; s.dispatchEvent(new Event('input'));
      for (const [f, q] of [['pickup', 'S4LD01'], ['dest', 'Port Tressler']]) { const i = document.querySelector('#cg-panel input[data-itemsearch=' + f + ']'); i.value = q; i.dispatchEvent(new Event('input')); await wait(200); click('#cg-panel [data-act=itempick][data-field=' + f + ']'); await wait(300); }
      await wait(200);`);
    await shot("cargo-add-item-filled");
    await js("click('#cg-panel [data-act=itemsave]'); await wait(600); document.querySelector('#cg-panel .cards').scrollIntoView(); await wait(200);");
    await shot("cargo-item-added");
  },
  async modules() {
    await js(`tab('@cargo'); await wait(900); await call({ type: 'cargo.setting', firstRunSeen: true });
      await addPage(${JSON.stringify(LING_PAGE)}, cv().entries[0].title);
      await addPage(${JSON.stringify(TUNGSTEN)}, 'Member | Small Haul | from Port Tressler', 5);
      await boxes('A', 0, 2, 12);
      for (const i of entryOf('B').items) await boxes('B', i.id, 1, 5);
      await call({ type: 'cargo.module', slot: 'module', option: 'cargo' }); await wait(300);
      click('#cg-autoplace'); await wait(800);`);
    await shot("cargo-galaxy-cargo-module");
    // At phone width the contracts sit below the ship: scroll the tab down to them.
    await cdp("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: false });
    await sleep(500);
    await js("document.getElementById('cg-panel').scrollIntoView(); await wait(300);");
    const { data } = await cdp("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(out, "cargo-contracts-390.png"), Buffer.from(data, "base64"));
    await js("document.getElementById('cargo-full').scrollTop = 0;");
    await cdp("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
    await js("click('#cg-gridsbtn'); await wait(300);");
    await shot("cargo-galaxy-grids");
    await js("click('#cg-gridsbtn'); window.pickModule('module', 'medical'); await wait(600);");
    await shot("cargo-galaxy-medical");
    await js("await call({ type: 'cargo.ship', className: 'AEGS_Retaliator' }); await call({ type: 'cargo.module', slot: 'front', option: 'cargo' }); await call({ type: 'cargo.module', slot: 'rear', option: 'cargo' }); await boxes('A', 0, 2, 4); for (const i of entryOf('B').items) await boxes('B', i.id, 1, 2); await wait(300); click('#cg-autoplace'); await wait(800);");
    await shot("cargo-retaliator");
    await js("window.pickModule('rear', 'ordnance'); await wait(600);");
    await shot("cargo-retaliator-no-cargo-grid");
    await js("await call({ type: 'cargo.ship', className: 'DRAK_Cutlass_Black' }); await wait(300); click('#cg-gridsbtn'); await wait(300);");
    await shot("cargo-no-unload-order");
    await js("click('#cg-gridsbtn'); await call({ type: 'cargo.ship', className: null }); await wait(500);");
    await shot("cargo-follow-the-game");
    // The list opened as a list box, since a headless shot cannot show a native dropdown.
    await js("const s = document.getElementById('cg-ship'); s.size = 8; s.style.position = 'relative'; s.style.zIndex = 20; s.selectedIndex = 0; await wait(300);");
    await shot("cargo-ship-list");
  },
  // The contract board (galaxy-quantum.jsonl, a fresh folder, and the demo relay of
  // crates/sc-service/tests/contracts.rs `board_demo`, its invite in INVITE).
  async board() {
    const invite = JSON.stringify(readFileSync(process.env.INVITE, "utf8").trim());
    const open = (letter) => `click('#cg-panel [data-act=back]'); await wait(200); click('#cg-panel .crow[data-id="' + entryOf('${letter}').id + '"]'); await wait(500);`;
    await js(`tab('@cargo'); await wait(900); await call({ type: 'cargo.setting', firstRunSeen: true });
      await call({ type: 'fleet.join', invite: ${invite}, handle: '' });
      for (let i = 0; i < 50 && !(cv().board && cv().board.availability === 'ready'); i++) await wait(200);
      await addPage(${JSON.stringify(LING_PAGE)}, cv().entries[0].title);
      const p = await call({ type: 'cargo.places' });
      const id = (name) => p.places.find((x) => x.name === name).id;
      await call({ type: 'cargo.add', title: 'Copper delivery', source: 'hand', items: [{ commodity: 'Copper', scu: 10, pickup: id('Lorville'), destination: id('Levski') }] });
      await wait(400); click('#cg-panel .crow[data-id="' + entryOf('A').id + '"]'); await wait(500);`);
    await shot("hp-cargo-share-button", "#cg-panel .hb-share");
    await js("click('#cg-panel [data-act=share]'); await wait(300);");
    await shot("hp-cargo-consent");
    await js("click('#cg-sharego'); await wait(1500);");
    await shot("hp-cargo-shared-ask", "#cg-panel .hb-share");
    await js("click('#cg-panel [data-act=loaded]'); await wait(500); document.querySelector('#cg-panel .hb-loaded').scrollIntoView({ block: 'center' }); await wait(200);");
    await shot("hp-cargo-loaded-undo", "#cg-panel .mcard");
    await js("const e = entryOf('A'); await call({ type: 'cargo.item.add', entry: e.id, commodity: 'Tin', scu: 2 }); await wait(500); document.querySelector('#cg-panel .hb-share').scrollIntoView({ block: 'center' }); await wait(200);");
    await shot("hp-cargo-changed", "#cg-panel .hb-share");
    await js("click('#cg-panel [data-act=share]'); await wait(300);");
    await shot("hp-cargo-update-dialog");
    await js("click('#cg-sharecancel'); " + open("B") + " click('#cg-panel [data-act=share]'); await wait(300); click('#cg-sharego'); await wait(3500);");
    await shot("hp-cargo-removed", "#cg-panel .hb-share");
    await js("click('#cg-panel [data-act=back]'); await wait(400);");
    await shot("hp-cargo-list", "#cg-panel .phead");
    await js("tab('@fleet'); await wait(900);");
    await shot("hp-fleet-board");
    await js("click('[data-hb=ask]'); await wait(1200);");
    await shot("hp-fleet-asked");
    await js("click('[data-hb=reply][data-answer=share]'); await wait(800);");
    await shot("hp-fleet-share-how");
  },
  async "galaxy-light"() { await galaxyLoad("light", [2, 1, 1]); },
  async "galaxy-middle"() { await galaxyLoad("middle", [10, 6, 2]); },
  async "galaxy-full"() { await galaxyLoad("full", [15, 20, 10]); },
  async "new-babbage"() {
    await js("tab('@cargo'); await wait(600); await call({ type: 'cargo.event', on: true }); await wait(500);");
    await shot("cargo-share-hint");
    await js("tab('@map'); await wait(900);");
    await shot("map-route-new-babbage");
    await js("tab('@cargo'); await wait(300); await call({ type: 'cargo.done', entry: entryOf('A').id }); await wait(500);");
    await shot("cargo-done");
  },
};

try {
  for (let i = 0; ; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${DEBUG}/json`)).json();
      const page = list.find((t) => t.type === "page");
      ws = new WebSocket(page.webSocketDebuggerUrl);
      break;
    } catch (e) {
      if (i > 50) throw e;
      await sleep(200);
    }
  }
  await new Promise((r) => ws.addEventListener("open", r));
  ws.addEventListener("message", (e) => {
    const m = JSON.parse(e.data);
    const w = waiting.get(m.id);
    if (!w) return;
    waiting.delete(m.id);
    if (m.error) w.reject(new Error(JSON.stringify(m.error)));
    else w.resolve(m.result);
  });
  await cdp("Page.enable");
  await cdp("Runtime.enable");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await cdp("Page.navigate", { url: `http://127.0.0.1:${port}/dash` });
  await sleep(2500);
  await js(PRELUDE);
  await STAGES[stage]();
} finally {
  if (ws) ws.close();
  chrome.kill();
}
