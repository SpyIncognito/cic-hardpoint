// Browser tests for the dashboard page on the Rust `hardpoint-service` binary, on synthetic telemetry:
// greyed controls, the dashboard picker and a ship change, the per-widget hide option, Enter and
// Escape in text fields, live pushes never replacing a control in use, and readable text fields.
//
// Needs Playwright (Chromium), which is not a dependency of this repository:
//   SC_PLAYWRIGHT=<dir with node_modules/playwright> node --test crates/sc-service/contract/dash-ui.test.mjs
// Build first (`cargo build` at the repository root). SC_CONTRACT_RUST_BIN overrides the binary. With
// SC_SHOTS=<dir> each case also saves its screenshots there, at 1920 x 1080.
//
// The telemetry is made up: the recordings are scrubbed (class_name "SHIP_CLASS"), so the ships
// carry class names that look like the game's (DRAK_Corsair, ANVL_Arrow); the game's exact
// strings are not assumed.

import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, before, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const BIN = process.env.SC_CONTRACT_RUST_BIN ?? join(ROOT, 'target/debug/hardpoint-service');
const SHOTS = process.env.SC_SHOTS;
let chromium = null;
try {
  const from = process.env.SC_PLAYWRIGHT ? join(resolve(process.env.SC_PLAYWRIGHT), 'package.json') : join(HERE, 'package.json');
  ({ chromium } = createRequire(from)('playwright'));
} catch { /* skipped below */ }
const skip = { skip: !chromium && 'Playwright is not available (set SC_PLAYWRIGHT)' };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// The page's text floor (dash.html MIN_TEXT).
const MIN_TEXT_PX = 10;

const D = 'VEHICLE_COMPONENT_DEPLOYMENT_STATE_';
// The VTOL switch on the starter tab of the layout that ships.
const SHIPPED = JSON.parse(readFileSync(join(ROOT, 'crates/sc-service/src/dashboard/default-layout.json'), 'utf8')).dashboards[0];
const VTOL = SHIPPED.tabs[0].widgets.find((w) => w.widget === 'vtol' || (w.bind?.kind === 'toggle' && w.bind.id === 'vtol')).id;
// No VTOL, no door locks, no g-meter; ESP arrives with enabled false. Wings and gear.
const corsair = (i) => ({ vehicle: { state: {
  name: 'Corsair', class_name: 'DRAK_Corsair', manufacturer: 'Drake Interplanetary', lights_enabled: true, health: 0.93,
  master_mode: { mode: 'VEHICLE_MASTER_MODE_SCM', spooled: true },
  annunciators: { pwr: 'ANNUNCIATOR_STATE_NOMINAL', wpn: 'ANNUNCIATOR_STATE_NOMINAL', thr: 'ANNUNCIATOR_STATE_NOMINAL', shld: 'ANNUNCIATOR_STATE_MINOR_ON', cool: 'ANNUNCIATOR_STATE_NOMINAL', qdrv: 'ANNUNCIATOR_STATE_OFF', radr: 'ANNUNCIATOR_STATE_NOMINAL', prox: 'ANNUNCIATOR_STATE_OFF', hit: 'ANNUNCIATOR_STATE_OFF', misl: 'ANNUNCIATOR_STATE_OFF' },
  flight: {
    state: { gear: `${D}RETRACTED`, transformation: `${D}DEPLOYED` },
    settings: { ifcs_coupled: { enabled: true, active: true }, ifcs_esp: {}, ifcs_g_safe: { enabled: true, active: true }, ifcs_cruise_mode: { enabled: true }, ifcs_speed_limiter: { enabled: true, active: true }, ifcs_gravity_compensation: { enabled: true, active: true }, ifcs_proximity_assist: { enabled: true } },
    instruments: { speed: 180 + (i % 50), hydrogen_fuel: 0.82, quantum_fuel: 0.64, altitude: 12500, radar_altitude: 3.4e38, heading: 271, boost: { output: 0.2, reserves: 0.9 } },
  },
  power: { powerplants: true, engines: true, weapons: true, coolers: true, life_support: true, shield_generators: true, shield_emitters: true, sensors: true, gravity_generators: true },
  shields: { level: 0.88, faces: [0.9, 0.85, 0.7, 0.95] },
} } });
const arrow = (i) => ({ vehicle: { state: {
  name: 'Arrow', class_name: 'ANVL_Arrow', manufacturer: 'Anvil Aerospace', health: 1,
  master_mode: { mode: 'VEHICLE_MASTER_MODE_NAVIGATION' },
  flight: { state: { gear: `${D}DEPLOYED` }, settings: { ifcs_coupled: { enabled: true, active: true }, ifcs_esp: { enabled: true, active: true } }, instruments: { speed: 40 + (i % 20), hydrogen_fuel: 1, quantum_fuel: 1, g_meter: { current: 1.1, max: 9 } } },
  shields: { level: 1, faces: [1, 1] },
} } });

function recording(file, arrowS, totalS) {
  const lines = [];
  for (let i = 0; i < totalS * 10; i++) lines.push(JSON.stringify({ t: i * 100, frame: i < arrowS * 10 ? arrow(i) : corsair(i) }));
  writeFileSync(file, `${lines.join('\n')}\n`);
}

async function startServer(dir, replay, extra = [], bin = BIN) {
  const config = join(dir, 'config');
  mkdirSync(join(config, 'hardpoint'), { recursive: true });
  const env = { ...process.env, XDG_CONFIG_HOME: config, APPDATA: config, SC_CONTROL_BUS_FILE: join(dir, 'bus.json') };
  const proc = spawn(bin, ['--port', '0', '--replay', replay, ...extra], { env, stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '';
  proc.stderr.on('data', (d) => (out += d));
  const port = await new Promise((res, rej) => {
    proc.stdout.on('data', (d) => { out += d; const m = out.match(/dashboard: http:\/\/127\.0\.0\.1:(\d+)\/dash/); if (m) res(Number(m[1])); });
    proc.once('exit', (c) => rej(new Error(`exited ${c}: ${out}`)));
    setTimeout(() => rej(new Error(`did not start: ${out}`)), 15000);
  });
  return { proc, url: `http://127.0.0.1:${port}`, settings: join(config, 'hardpoint') };
}
const stop = (s) => new Promise((r) => { if (!s || s.proc.exitCode !== null) return r(); s.proc.once('exit', r); s.proc.kill('SIGINT'); });
// The test relay (an example in sc-service: `cargo build -p sc-service --examples`), with made-up
// members, for the fleet panel.
const RELAY = process.env.SC_TEST_RELAY_BIN ?? join(ROOT, 'target/debug/examples/fleet_test_relay');
async function startRelay(extra = []) {
  const proc = spawn(RELAY, extra, { stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '';
  const invite = await new Promise((res, rej) => {
    proc.stdout.on('data', (d) => { out += d; const m = out.match(/invite: (\S+)/); if (m) res(m[1]); });
    proc.once('exit', (c) => rej(new Error(`relay exited ${c}: ${out}`)));
    setTimeout(() => rej(new Error(`relay did not start: ${out}`)), 15000);
  });
  return { proc, invite };
}
/** Joins the test relay's fleet once per service; the service keeps it for later pages. */
async function joinFleet(page, invite) {
  await page.waitForFunction(() => typeof fleet !== 'undefined' && fleet);
  await page.evaluate((inv) => { if (fleet.link.state === 'none') send({ type: 'fleet.join', invite: inv, handle: 'Tester' }); }, invite);
  await page.waitForFunction(() => fleet.link.state === 'online' && fleet.members.length >= 2, null, { timeout: 15000 });
}

let browser, dir, rec, recAC;
const errors = [];
before(async () => {
  if (!chromium) return;
  dir = mkdtempSync(join(tmpdir(), 'sc-dash-ui-'));
  rec = join(dir, 'corsair.jsonl');
  recAC = join(dir, 'arrow-then-corsair.jsonl');
  recording(rec, 0, 120);
  recording(recAC, 6, 60);
  browser = await chromium.launch();
  if (SHOTS) mkdirSync(SHOTS, { recursive: true });
});
after(async () => {
  if (browser) await browser.close();
  if (dir) rmSync(dir, { recursive: true, force: true });
});

async function open(server, path = '/dash', viewport = { width: 1920, height: 1080 }) {
  const page = await browser.newPage({ viewport });
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(`${server.url}${path}`);
  await page.waitForFunction(() => typeof dash !== 'undefined' && dash && vals);
  return page;
}
const shot = async (page, name) => { if (SHOTS) await page.screenshot({ path: join(SHOTS, name) }); };
/** Every visible one-line field resolves an accept target (its button, or blur). */
const unaccepted = (page) => page.evaluate(() => [...document.querySelectorAll('input')]
  .filter((el) => el.offsetParent && isOneLine(el) && !acceptTarget(el))
  .map((el) => el.id || el.outerHTML.slice(0, 80)));

describe('a new install (Rust service)', () => {
  it('fits the shipped layout to a narrow window once, and keeps the default where it fits', skip, async () => {
    const narrow = await startServer(join(dir, 'fit-1440'), rec);
    const wide = await startServer(join(dir, 'fit-1920'), rec);
    try {
      const page = await open(narrow, '/dash', { width: 1440, height: 900 });
      await page.waitForFunction(() => dash.cell === 48);
      assert.ok(await page.evaluate(() => $('stage').scrollWidth <= $('stage').clientWidth), 'nothing cut at the side');
      await page.close();
      const again = await open(narrow, '/dash', { width: 1920, height: 1080 });
      await again.waitForTimeout(500);
      assert.equal(await again.evaluate(() => dash.cell), 48, 'a saved size is never changed');
      await again.close();
      const roomy = await open(wide);
      await roomy.waitForTimeout(500);
      assert.equal(await roomy.evaluate(() => dash.cell), undefined, 'the default 72 px');
      await roomy.close();
    } finally {
      await stop(narrow);
      await stop(wide);
    }
  });
});

// The default board's script time at 1024 x 600 (0.4.1: about 5 ms a second). The limit leaves room
// for a loaded machine, and catches a widget that redraws every frame while nothing changes.
const SCRIPT_MS_PER_S_LIMIT = 12;

describe('the default board\'s cost (Rust service)', () => {
  it(`spends under ${SCRIPT_MS_PER_S_LIMIT} ms of script a second at 1024 x 600`, skip, async () => {
    const server = await startServer(join(dir, 'cost'), rec);
    try {
      const page = await open(server, '/dash', { width: 1024, height: 600 });
      await page.waitForTimeout(2500);
      const cdp = await page.context().newCDPSession(page);
      await cdp.send('Performance.enable');
      const metrics = async () => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value]));
      const m0 = await metrics();
      await page.waitForTimeout(5000);
      const m1 = await metrics();
      const perS = ((m1.ScriptDuration - m0.ScriptDuration) * 1000) / (m1.Timestamp - m0.Timestamp);
      console.log(`# default board script time: ${perS.toFixed(1)} ms/s`);
      assert.ok(perS < SCRIPT_MS_PER_S_LIMIT, `${perS.toFixed(1)} ms/s`);
      await page.close();
    } finally {
      await stop(server);
    }
  });
});

describe('dashboard page (Rust service, synthetic Corsair)', () => {
  let s1, relay;
  before(async () => { if (chromium) { relay = await startRelay(['--members', '4']); s1 = await startServer(join(dir, 's1'), rec); } });
  after(async () => { await stop(s1); await stop(relay); });

  it('greys what the Corsair lacks after 10 s, keeps it clickable, and shows why', skip, async () => {
    const page = await open(s1);
    await page.waitForFunction(() => vals.support && vals.support.vtol, null, { timeout: 15000 });
    const vtol = await page.evaluate(() => vals.support.vtol);
    assert.deepEqual(vtol, { state: 'absent', reason: 'this ship does not report it' });
    assert.equal((await page.evaluate(() => vals.support.esp)).state, 'unavailable');
    await page.waitForTimeout(300);
    const greyed = await page.$$eval('.gwrap', (els) => els.map((e) => e.getAttribute('title')));
    assert.ok(greyed.includes('VTOL: this ship does not report it'), JSON.stringify(greyed));
    assert.ok(greyed.includes('LOCK: this ship does not report it'));
    assert.ok(greyed.includes('ESP: not available'));
    // The gear and wings are not greyed; a greyed toggle still sends the game's own toggle.
    assert.equal(await page.evaluate(() => vals.toggles.vtol.click.type), 'press');
    await page.hover(`.grid-stack-item[gs-id="${VTOL}"]`);
    await page.waitForTimeout(200);
    assert.ok(await page.isVisible(`.grid-stack-item[gs-id="${VTOL}"] .gtip`));
    await shot(page, 'greyed-controls-tooltip-1920x1080.png');
    await page.close();
  });

  it('the picker makes a dashboard for the ship, in its maker\'s theme, with the switch checkbox', skip, async () => {
    const page = await open(s1);
    await page.click('[data-do=boards]');
    await page.waitForSelector('#dash-panel:not([hidden])');
    assert.equal(await page.textContent('#dash-panel .ship'), 'CorsairDRAK_Corsair', 'the ship name and its class');
    assert.equal(await page.isChecked('#dp-switch'), false, 'off by default');
    await page.click('[data-dp=create]');
    await page.waitForFunction(() => board && board.id === 'drak_corsair');
    assert.equal(await page.evaluate(() => document.body.dataset.theme), 'drake');
    await page.check('#dp-switch');
    await page.waitForFunction(() => boards.switchOnShipChange);
    // Rename with Enter; Escape puts the name back.
    await page.click('[data-dp=rename][data-id=generic]');
    await page.fill('#dp-name', 'All ships');
    assert.deepEqual(await unaccepted(page), []);
    await page.press('#dp-name', 'Enter');
    await page.waitForFunction(() => boards.list[0].name === 'All ships');
    await page.click('[data-dp=rename][data-id=drak_corsair]');
    await page.fill('#dp-name', 'Nope');
    await page.press('#dp-name', 'Escape');
    assert.equal(await page.inputValue('#dp-name'), 'Drake Corsair', 'Escape restores');
    await page.click('[data-dp=rename-cancel]');
    await page.waitForTimeout(300);
    await shot(page, 'dashboard-picker-ship-dashboard-1920x1080.png');
    // Back to the generic one by hand, for the next cases.
    await page.click('[data-dp=select][data-id=generic]');
    await page.waitForFunction(() => board.id === 'generic');
    await page.close();
  });

  it('Reset starter tab names the tab it puts back, from the layout that ships', skip, async () => {
    const page = await open(s1);
    await page.click('[data-do=edit]');
    await page.waitForSelector('#props [data-t=starter]');
    await page.click('#props [data-t=starter]');
    await page.waitForFunction(() => $('dlg').open);
    assert.equal(await page.textContent('#dlg-body'), `Put the ${SHIPPED.tabs[0].name} tab back as shipped? Your changes to it are lost; other tabs stay as they are.`);
    assert.equal(SHIPPED.tabs[0].name, 'Ship');
    await page.click('#dlg-buttons [data-choice="0"]');
    assert.ok(!(await page.evaluate(() => $('dlg').open)), 'Cancel closes it');
    await page.close();
  });

  it('a file widget greys as a native one does: by its data id, with the reason and the tip, and is never hidden', skip, async () => {
    const page = await open(s1);
    // VTOL is a widget with its own file since 0.4.2 (p1), before that a generated one.
    await page.waitForFunction(() => vals.support && vals.support.vtol && W3 && (W3.entries.has('vtol') || W3.generatedById.has('vtol')), null, { timeout: 15000 });
    // The tab as shipped goes back at the end, for the cases after this one.
    const before = await page.evaluate(() => structuredClone(shown()));
    const save = (tab) => page.evaluate((tab) => new Promise((res) => send({ type: 'dash.saveTab', tab }, res)), tab);
    assert.deepEqual(await save({ ...before, widgets: [{ id: 'v2', kind: 'widget', widget: 'vtol', look: 'button', x: 0, y: 0, w: 3, h: 3 }] }), []);
    const tile = '.grid-stack-item[gs-id="v2"]';
    await page.waitForSelector(`${tile} .gwrap`, { state: 'attached' });
    assert.equal(await page.getAttribute(`${tile} .gwrap`, 'title'), 'VTOL: this ship does not report it');
    assert.ok(await page.$(`${tile} svg`), 'the view stays drawn under the grey');
    await page.hover(tile);
    await page.waitForTimeout(200);
    assert.ok(await page.isVisible(`${tile} .gtip`));
    await shot(page, 'greyed-format2-widget-1920x1080.png');
    // "Hide when this ship lacks it" is gone (spec 4): a saved one is dropped, the tile stays greyed.
    assert.deepEqual(await save({ ...before, widgets: [{ id: 'v2', kind: 'widget', widget: 'vtol', look: 'button', x: 0, y: 0, w: 3, h: 3, hideUnsupported: true }] }), []);
    await page.waitForTimeout(300);
    assert.ok(await page.isVisible(`${tile} svg`), 'shown, greyed');
    await page.click('[data-do=edit]');
    await page.click(tile);
    await page.waitForSelector('#props h2');
    assert.equal(await page.$('#p-hide'), null);
    await page.click('[data-do=done]');
    assert.deepEqual(await save(before), []);
    await page.close();
  });

  it('edit mode offers no hide choice: greying is the one behaviour', skip, async () => {
    const page = await open(s1);
    await page.waitForFunction(() => vals.support && vals.support.vtol, null, { timeout: 15000 });
    await page.click('[data-do=edit]');
    await page.click(`.grid-stack-item[gs-id="${VTOL}"]`);
    await page.waitForSelector('#props h2');
    assert.deepEqual(await unaccepted(page), []);
    assert.equal(await page.$('#p-hide'), null);
    assert.doesNotMatch(await page.textContent('#props'), /Hide when/);
    await page.click('[data-do=done]');
    await page.close();
  });

  it('fleet groups: Enter saves the name, Escape restores it; the field is readable', skip, async () => {
    const page = await open(s1);
    await joinFleet(page, relay.invite);
    await page.waitForFunction(() => fleet && fleet.members.length);
    await page.click('[data-f=add]');
    await page.fill('#fleet-name', 'Wing one');
    const colors = await page.evaluate(() => { const c = getComputedStyle($('fleet-name')); return [c.color, c.backgroundColor]; });
    assert.notEqual(colors[0], colors[1]);
    assert.notEqual(colors[1], 'rgb(255, 255, 255)', 'never the native white field');
    await shot(page, 'fleet-group-name-rsi-1920x1080.png');
    assert.deepEqual(await unaccepted(page), []);
    // Enter while an input method is composing never saves.
    await page.evaluate(() => $('fleet-name').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true })));
    assert.ok(await page.evaluate(() => $('dlg').open), 'composing: still open');
    // The page has no textarea today; one in a dialog keeps Enter for a new line.
    await page.evaluate(() => { const t = document.createElement('textarea'); t.id = 'probe'; $('dlg-body').append(t); });
    await page.fill('#probe', 'a');
    await page.press('#probe', 'Enter');
    assert.equal(await page.inputValue('#probe'), 'a\n');
    assert.ok(await page.evaluate(() => $('dlg').open), 'a textarea does not accept the dialog');
    await page.evaluate(() => $('probe').remove());
    await page.press('#fleet-name', 'Enter');
    await page.waitForFunction(() => fleet.view.groups.some((g) => g.name === 'Wing one'));
    await page.click('[data-f=rename]');
    await page.fill('#fleet-name', 'Changed');
    await page.press('#fleet-name', 'Escape');
    assert.equal(await page.inputValue('#fleet-name'), 'Wing one');
    assert.ok(await page.evaluate(() => $('dlg').open), 'the first Escape only undoes');
    await page.press('#fleet-name', 'Escape');
    assert.ok(!(await page.evaluate(() => $('dlg').open)));
    assert.ok(await page.evaluate(() => fleet.view.groups.some((g) => g.name === 'Wing one')));
    await page.close();
  });

  // The level became a look of Shields, a panel that also draws its faces list.
  // Reads goes by the look: Readout draws the one level slot, so it may read a crewmate.
  it('a Shields tile in its level readout reads a crewmate: added, set to Rook, saved, and Rook\'s level draws', skip, async () => {
    // Its own service and relay, on an empty tab, so the Shields panel has room to go.
    const root = join(dir, 'reads-shields');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
      dashboards: [{ id: 'generic', name: 'Generic', theme: 'rsi', cell: 48, tabs: [{ id: 'main', name: 'Reads', rows: 12, widgets: [] }] }] }));
    const own = await startRelay(['--members', '4']);
    const server = await startServer(root, rec);
    try {
    const page = await open(server);
    await joinFleet(page, own.invite);
    const rook = await page.evaluate(() => (fleet.members.find((m) => m.handle === 'Rook' && !m.ship && !m.me) || {}).member);
    assert.ok(rook, 'Rook is on a card');
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.entries.size > 0);
    await page.click('[data-do=edit]');
    await page.click('[data-do=pane-add]');
    await page.fill('#q', 'shields');
    await page.locator('#items .item').filter({ has: page.locator('span', { hasText: /^Shields$/ }) }).click();
    await page.waitForSelector('#items .lpick');
    const at = await page.evaluate(() => entry3('panel.shields').looks.findIndex((l) => l.name === 'readout'));
    assert.ok(at >= 0, 'Shields offers Level readout');
    await page.click(`#items .lpick[data-look="${at}"]`);
    const id = await page.evaluate(() => selected);
    // A look that draws the faces list offers no Reads; the level readout does.
    await page.evaluate((id) => { const w = work.widgets.find((x) => x.id === id); switchType3(w, 'plan'); picking = null; selected = id; drawAll(); renderBar(); renderPane(); }, id);
    assert.equal(await page.locator('#p-reads').count(), 0, 'the plan draws the faces: no Reads');
    await page.selectOption('#p-look2', 'readout');
    await page.selectOption('#p-reads', rook);
    await page.click('[data-do=save]');
    await page.waitForFunction((id) => !dirty() && dash.tabs.some((t) => t.widgets.some((w) => w.id === id && w.reads)), id, { timeout: 10000 });
    const got = await page.waitForFunction(({ id, rook }) => {
      const m = fleet.members.find((x) => x.member === rook && !x.ship);
      const want = m && m.values && m.values['ship.shields'] && m.values['ship.shields'].text;
      const tile = document.querySelector(`.grid-stack-item[gs-id="${id}"]`);
      const texts = tile ? [...tile.querySelectorAll('svg text')].map((t) => t.textContent) : [];
      return want && texts.some((t) => t.includes('Rook')) && texts.some((t) => t === want || t.startsWith(want.replace('%', ''))) ? { want, texts } : null;
    }, { id, rook }, { timeout: 15000 });
    const { want, texts } = await got.jsonValue();
    assert.ok(texts.length && want, JSON.stringify({ want, texts }));
    await shot(page, 'shields-readout-reads-rook-1920x1080.png');
    await page.close();
    } finally {
      await stop(server);
      await stop(own);
    }
  });

  it('an open group list in the fleet detail is never replaced by a push', skip, async () => {
    const page = await open(s1);
    await joinFleet(page, relay.invite);
    await page.waitForFunction(() => fleet && fleet.members.length);
    await page.click('#fleet .fcard');
    await page.waitForSelector('#fd-group');
    // Open the list (the click focuses it and opens it) and hold it open while pushes arrive. Marked
    // once focused: before that a push may redraw the detail, as it should.
    await page.click('#fd-group');
    await page.evaluate(() => { $('fd-group').__mark = 'same'; });
    // Each fleet push replaces the page's fleet object, so a mark on it shows whether pushes came.
    await page.evaluate(() => { fleet.__mark = 'before'; });
    await page.waitForTimeout(2000);
    // Assert: the element is the one marked before (not a replacement) and still has the focus;
    // headless Chromium draws no native list, so "open" is checked as focus on the same element.
    const r = await page.evaluate(() => ({ same: $('fd-group').__mark === 'same', focused: document.activeElement === $('fd-group'), replaced: fleet.__mark !== 'before' }));
    assert.ok(r.same, 'the same select element');
    assert.ok(r.focused, 'still focused');
    assert.ok(r.replaced, 'pushes kept arriving');
    // On blur it catches up.
    await page.keyboard.press('Escape');
    await page.evaluate(() => $('fd-group').blur());
    await page.waitForTimeout(1200);
    assert.notEqual(await page.evaluate(() => $('fd-group').__mark), 'same', 'redrawn after blur');
    await page.close();
  });

  it('a card click toggles its detail: the same card closes it, another switches; Close stays', skip, async () => {
    const page = await open(s1);
    await joinFleet(page, relay.invite);
    await page.waitForFunction(() => fleet && fleet.members.length >= 2);
    const state = () => page.evaluate(() => ({
      open: !$('fleet-detail').hidden,
      member: fleetDetail,
      sel: [...document.querySelectorAll('#fleet [data-member].sel')].map((c) => c.dataset.member),
    }));
    // The clicks land mid-push: a redraw held while the pointer is down must not swallow them.
    const card = (i) => page.locator('#fleet [data-member]').nth(i);
    const [a, b] = [await card(0).getAttribute('data-member'), await card(1).getAttribute('data-member')];
    await card(0).click();
    assert.deepEqual(await state(), { open: true, member: a, sel: [a] });
    assert.equal(await card(0).getAttribute('aria-pressed'), 'true');
    await shot(page, 'fleet-card-selected-1920x1080.png');
    await page.waitForTimeout(600);
    await card(0).click();
    assert.deepEqual(await state(), { open: false, member: null, sel: [] });
    await card(0).click();
    await page.waitForTimeout(600);
    await page.locator(`#fleet [data-member="${b}"]`).click();
    assert.deepEqual(await state(), { open: true, member: b, sel: [b] });
    await page.click('#fleet-detail [data-fd="close"]');
    assert.deepEqual(await state(), { open: false, member: null, sel: [] });

    // The admiral view's rows toggle the same way.
    await page.click('#fleet [data-f="admiral"]');
    await page.waitForSelector('#fleet .arow');
    const row = page.locator('#fleet .arow').first();
    const r = await row.getAttribute('data-member');
    await row.click();
    assert.deepEqual(await state(), { open: true, member: r, sel: [r] });
    await page.waitForTimeout(600);
    await page.locator(`#fleet .arow[data-member="${r}"]`).click();
    assert.deepEqual(await state(), { open: false, member: null, sel: [] });
    await page.click('#fleet [data-f="admiral"]');
    await page.waitForSelector('#fleet .fcard');
    await page.close();
  });

  it('themes are JSON only: the All tabs pane picks a theme and offers no editor', skip, async () => {
    const page = await open(s1);
    await page.click('[data-do=edit]');
    await page.click('[data-scope=all]');
    await page.waitForSelector('#d-theme');
    assert.equal(await page.$('[data-t=themes]'), null);
    assert.equal(await page.$('#theme-panel'), null);
    assert.deepEqual(await unaccepted(page), []);
    await page.click('[data-do=done]');
    await page.close();
  });
});

describe('a ship change with switching on (Rust service, Arrow then Corsair)', () => {
  let s2, relay2;
  before(async () => {
    if (!chromium) return;
    // The dashboards from the first server: the Corsair's, switching on, the generic one shown.
    mkdirSync(join(dir, 's2/config/hardpoint'), { recursive: true });
    copyFileSync(join(dir, 's1/config/hardpoint/dashboards.json'), join(dir, 's2/config/hardpoint/dashboards.json'));
    relay2 = await startRelay(['--members', '2']);
    s2 = await startServer(join(dir, 's2'), recAC);
  });
  after(async () => { await stop(s2); await stop(relay2); });

  it('shows the Drake dashboard 2 s after the Corsair is recognised, and a single-tab window follows by name', skip, async () => {
    const page = await open(s2);
    const kiosk = await open(s2, '/dash?tab=main&kiosk=1');
    assert.equal(await page.evaluate(() => board.id), 'generic');
    await page.waitForFunction(() => vals.ship && vals.ship.className === 'ANVL_Arrow', null, { timeout: 8000 });
    await page.waitForFunction(() => board.id === 'drak_corsair', null, { timeout: 15000 });
    assert.equal(await page.evaluate(() => document.body.dataset.theme), 'drake');
    await kiosk.waitForFunction(() => board.id === 'drak_corsair');
    assert.equal(await kiosk.evaluate(() => [currentId, new URL(location.href).searchParams.get('tab')].join()), 'drak_corsair-main,drak_corsair-main');
    await page.waitForFunction(() => vals.support && vals.support.vtol, null, { timeout: 15000 });
    await page.waitForTimeout(400);
    await shot(page, 'drake-ship-dashboard-auto-selected-1920x1080.png');
    // Drake: the fleet group field.
    await joinFleet(page, relay2.invite);
    await page.click('[data-f=add]');
    await page.fill('#fleet-name', 'Escort');
    await shot(page, 'fleet-group-name-drake-1920x1080.png');
    await page.press('#fleet-name', 'Escape');
    await page.press('#fleet-name', 'Escape');
    await kiosk.close();
    await page.close();
    assert.deepEqual(errors, []);
  });
});

describe('widget files: the add list, the load report and Duplicate and edit (Rust service)', () => {
  let s, exeDir;
  // Two broken widget files and a broken catalog file of the player's, and a shipped widget file
  // beside a copy of the exe with a stray comma, so the exe's own copy stands in.
  before(async () => {
    if (!chromium) return;
    const root = join(dir, 'files');
    exeDir = join(root, 'exe');
    mkdirSync(join(exeDir, 'shipped/widgets'), { recursive: true });
    copyFileSync(BIN, join(exeDir, 'hardpoint-service'));
    // The shipped types file beside the exe with a stray comma: the exe's own copy stands in.
    mkdirSync(join(exeDir, 'shipped/format3'), { recursive: true });
    const types = readFileSync(join(ROOT, 'pages/format3/types.json'), 'utf8');
    writeFileSync(join(exeDir, 'shipped/format3/types.json'), types.replace(/\}\s*$/, ',}\n'));
    const hp = join(root, 'config/hardpoint');
    mkdirSync(join(hp, 'widgets/broken-one'), { recursive: true });
    mkdirSync(join(hp, 'widgets/broken-two'), { recursive: true });
    mkdirSync(join(hp, 'catalog'), { recursive: true });
    // A format 2 folder is named whole with the way to convert it; format 3 files are checked.
    writeFileSync(join(hp, 'widgets/broken-one/widget.json'), '{ "format": 2, "widget": { "id": "broken-one", }\n');
    writeFileSync(join(hp, 'widgets/broken-two/widget.json'), JSON.stringify({ format: 2, widget: { id: 'broken-two', name: 'Broken', group: 'Ship', type: 'switch', data: { state: 'gear' } } }));
    writeFileSync(join(hp, 'widgets/broken-three.json'), '{ "format": 3, "widgets": { "broken-three": { } ');
    writeFileSync(join(hp, 'widgets/broken-four.json'), JSON.stringify({ format: 3, widgets: { 'broken-four': { name: 'Broken', category: 'Ship', theme: 'default', data: 'no.such.data', types: { rocker: {} } } } }));
    writeFileSync(join(hp, 'catalog/values.json'), '{ "values": [ }');
    s = await startServer(root, rec, [], join(exeDir, 'hardpoint-service'));
  });
  after(async () => { await stop(s); });

  const editing = async (viewport) => {
    const page = await open(s, '/dash', viewport);
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.entries.size > 0);
    await page.click('[data-do=edit]');
    await page.click('[data-do=pane-add]');
    await page.waitForFunction(() => document.querySelectorAll('#cat option').length > 1);
    return page;
  };

  it('the add list filters by widget group: each choice shows its own widgets, the new ones included', skip, async () => {
    const page = await editing();
    const choices = await page.$$eval('#cat option', (os) => os.map((o) => [o.value, o.textContent]));
    assert.deepEqual(choices[0], ['', 'All groups']);
    const groups = choices.slice(1).map(([v]) => v);
    // The status grid was the last native entry, so no entry is left outside a widget group.
    assert.ok(groups.includes('Ship') && !groups.includes('More widgets'), groups.join(', '));
    assert.ok(!groups.includes('Lamps') && !groups.includes('Toggles'), 'no kind choices');
    // The bare actions sit under their game category, never one heading of them all.
    assert.ok(groups.includes('Actions: Emotes') && groups.includes('Actions: Salvage') && !groups.includes('Actions'), groups.join(', '));
    const total = await page.evaluate(() => shownItems.length);
    let sum = 0;
    for (const g of groups) {
      await page.selectOption('#cat', g);
      const got = await page.evaluate(() => ({ n: shownItems.length, groups: [...new Set(shownItems.map(groupOf))], heads: [...document.querySelectorAll('#items .ihead')].map((h) => h.textContent), texts: shownItems.map((it) => it.text) }));
      assert.ok(got.n > 0, `${g} shows nothing`);
      assert.deepEqual([got.groups, got.heads], [[g], [g]], g);
      if (g === 'Ship') assert.ok(got.texts.includes('Landing gear'), 'a format 2 widget shows under its group');
      if (g === 'Ship') assert.ok(got.texts.includes('Speed'), 'a generated widget shows under its group');
      if (g === 'Actions: Seat') assert.ok(got.texts.includes('Eject'), 'an action shows under its category');
      sum += got.n;
    }
    assert.equal(sum, total, 'every entry is in one group');
    await page.selectOption('#cat', '');
    assert.equal(await page.evaluate(() => shownItems.length), total);
    await page.close();
  });

  // The catalog id an add list entry stands for, through an alias; none for a native panel.
  const catalogIds = (page) => page.evaluate(() => paletteItems().map((it) => {
    const id = it.kind === 'widget' ? it.widget.replace(/^list\./, '') : it.bind.kind === 'mode' ? 'master_mode'
      : ['value', 'toggle', 'action'].includes(it.bind.kind) ? it.bind.id : null;
    return id && { id: W3.aliases[id] || id, widget: it.kind === 'widget' };
  }).filter(Boolean));

  it('the add list names no catalog id twice, over the real list', skip, async () => {
    const page = await editing();
    const ids = (await catalogIds(page)).map((x) => x.id);
    // 0.4.2 made each on/off setting, Shields and the IFCS sets one entry: 272 entries became 232.
    assert.ok(ids.length > 220, `${ids.length} entries on catalog ids`);
    assert.deepEqual(ids.filter((id, i) => ids.indexOf(id) !== i), []);
    assert.equal(await page.textContent('#count'), `${await page.evaluate(() => paletteItems().length)} to choose from`);
    await page.close();
  });

  it('every catalog value, state, list and action is one widget entry in the add list', skip, async () => {
    const page = await editing();
    const got = await catalogIds(page);
    const want = await page.evaluate(() => {
      const states = new Set(fileStates.map((s) => s.id));
      // An alias is its target's entry, and a value that is also a state is the state's (plan 1c).
      const values = cat.values.map((v) => v.id).filter((id) => !W3.aliases[id] && !states.has(id));
      // An action a retire row hands to another widget is that widget's press, and a value whose
      // widget a row moves into another (the shield level into Shields) is that widget's look: neither is an entry.
      const absorbed = new Set(W3.migrations.filter(([kind, , of, widget]) => (kind === 'action' || kind === 'widget') && of !== widget).map((r) => r[2]));
      return [...values.filter((id) => !absorbed.has(id)), ...states, 'weapons', ...cat.gameActions.map((a) => a.name).filter((n) => !absorbed.has(n))];
    });
    assert.equal(new Set(want).size, want.length);
    const widgets = got.filter((x) => x.widget).map((x) => x.id);
    for (const id of want) assert.equal(widgets.filter((x) => x === id).length, 1, id);
    assert.deepEqual(got.filter((x) => !x.widget), [], 'no native entry on a catalog id');
    await page.close();
  });

  it('an action another widget took in is not in the add list, and its old name and a look title find that widget', skip, async () => {
    const page = await editing();
    const got = await page.evaluate(() => {
      const absorbed = W3.migrations.filter(([kind, , of, widget]) => kind === 'action' && of !== widget).map(([, , of, widget]) => [of, widget]);
      const ids = new Set(paletteItems().map((it) => it.widget));
      return { absorbed, listed: absorbed.filter(([of]) => ids.has(of)).map(([of]) => of) };
    });
    assert.ok(got.absorbed.some(([of, w]) => of === 'v_toggle_landing_system' && w === 'gear'), JSON.stringify(got.absorbed));
    assert.deepEqual(got.listed, [], 'no absorbed action has its own entry');
    const found = async (q) => {
      await page.fill('#q', q);
      await page.waitForTimeout(250);
      return page.evaluate(() => shownItems.map((it) => it.widget || it.kind));
    };
    for (const [q, widget] of [['v_toggle_landing_system', 'gear'], ['toggle landing system', 'gear'], ['set master mode to nav', 'master_mode'],
      ['flight ready', 'seq.flight_ready'], ['x-ray', 'panel.body'], ['temperature', 'actor.body_temperature'],
      ['status', 'panel.status'], ['contract', 'panel.contract'], ['gear lever', 'gear']]) {
      const shown = await found(q);
      assert.ok(shown.includes(widget), `${q}: ${shown.join(', ')}`);
    }
    await page.close();
  });

  // The fix round on 0.4.2 saw "gravity" list Gravity compensation as "press: IFCS - Gravity
  // Compensation - Enable" where every other switch said its types.
  it('the new switches and latches found by name say their types; a search on a press it took in adds that press', skip, async () => {
    const page = await editing();
    const rows = async (q) => {
      await page.fill('#q', q);
      return page.evaluate(() => [...document.querySelectorAll('#items .item')].map((b) => [b.querySelector('span').textContent, b.querySelector('small').textContent]));
    };
    const names = ['Cruise mode', 'Gravity compensation', 'Speed limiter', 'Gimbals locked', 'Precision lines', 'Lead or lag pips', 'Fade pips',
      'Magnify symbology', 'Staggered fire', 'Doors', 'IFCS core', 'IFCS stability', 'Wind compensation', 'IFCS command behaviour'];
    for (const n of names) {
      const row = (await rows(n.toLowerCase())).find(([t]) => t === n);
      assert.ok(row, `${n} is found by its name`);
      assert.match(row[1], /^\d+ types?$/, `${n}: ${row[1]}`);
    }
    assert.deepEqual((await rows('gravity')).find(([t]) => t === 'Gravity compensation'), ['Gravity compensation', '15 types'], 'latching and momentary pushes and a vertical rocker added');
    // The press words are the picker's (catalog.actions, actions.json's label or the game's name).
    const byPress = (await rows('IFCS - Gravity Compensation - Toggle')).find(([t]) => t === 'Gravity compensation');
    assert.match(byPress[1], /^15 types; press: IFCS - Gravity Compensation - Toggle$/);
    // The old name still finds the renamed one.
    assert.ok((await rows('lag pips')).some(([t]) => t === 'Lead or lag pips'));
    await page.close();
  });

  it('a generated widget placed from the add list draws its default type and offers only the types that fit', skip, async () => {
    const page = await editing();
    const place = async (id, name) => {
      assert.equal(await page.evaluate((id) => entry3(id), id), null, 'the page has it in the compact list only');
      await page.fill('#q', id);
      await page.locator('#items .item', { hasText: name }).first().click();
      await page.waitForSelector('#items .lpick');
      return page.evaluate(() => {
        const w = work.widgets.find((x) => x.id === selected);
        const e = entry3(w.widget);
        const fits = (l) => (W3.f3.types[l.f3.type] || {}).fits || [];
        return {
          widget: w.widget, look: w.look, default: e.default, type: e.type,
          looks: e.looks.map((l) => l.name), types: e.looks.map((l) => l.f3.type), offered: e.looks.map(fits),
          dropdown: [...document.querySelectorAll('#p-look2 option')].map((o) => o.value),
          strip: [...document.querySelectorAll('#items .lpick small')].length,
          pressed: [...document.querySelectorAll('#items .lpick[aria-pressed=true] small')].map((s) => s.textContent),
          fitting: Object.entries(W3.f3.types).filter(([, t]) => (t.fits || []).includes('number')).map(([id]) => id),
        };
      });
    };
    // Vertical speed has no fraction and no scale: no bar to fill, so plain Readout. (Speed is on
    // the starter board, so the page has its whole model already.)
    const speed = await place('ship.vertical_speed', 'Vertical speed');
    assert.equal(speed.look, 'readout', 'placed as Readout');
    assert.ok(!speed.looks.includes('bar'), speed.looks.join(', '));
    await page.click('#items [data-back]');
    const got = await place('ship.hydrogen_fuel', 'Hydrogen');
    assert.equal(got.widget, 'ship.hydrogen_fuel');
    assert.equal(got.look, got.default, 'placed with its default look');
    assert.deepEqual(got.dropdown, got.looks);
    assert.equal(got.strip, got.looks.length);
    assert.equal(got.pressed.length, 1);
    for (const f of got.offered) assert.ok(f.includes(got.type), `${f} fits ${got.type}`);
    for (const t of got.types) assert.ok(got.fitting.includes(t), `${t} is a shared type that fits a number`);
    assert.ok(got.looks.includes('readout') && got.looks.includes('bar'), got.looks.join(', '));
    // A board widget has a view only once its type compiled and drew.
    await page.waitForFunction(() => fileViews.has(selected));
    // Picking another type in the strip changes the widget just placed, and goes back to the list.
    await page.click(`#items .lpick[data-look="${got.looks.indexOf('readout')}"]`);
    assert.equal(await page.evaluate(() => work.widgets.find((x) => x.id === selected).look), 'readout');
    assert.equal(await page.locator('#items .lpick').count(), 0);
    await page.close();
  });

  it('Settings opens the game connection from a fresh install without edit mode, from the bar and from #settings', skip, async () => {
    const page = await open(s);
    await page.waitForSelector('[data-do=settings]');
    assert.equal(await page.evaluate(() => editing), false);
    await page.click('[data-do=settings]');
    await page.waitForSelector('#game-settings:not([hidden])');
    await page.waitForFunction(() => document.querySelector('#game-settings').textContent.includes('Game connection'));
    assert.ok(await page.locator('#game-settings #g-address').count(), 'the address field');
    assert.equal(await page.evaluate(() => editing), false, 'still not editing');
    await page.click('#gs-close');
    assert.equal(await page.locator('#game-settings[hidden]').count(), 1);
    await page.evaluate(() => { location.hash = '#settings'; });
    await page.waitForSelector('#game-settings:not([hidden])');
    await page.close();
  });

  it('a widget just added can be removed from the pane it is in, before and after a look is picked', skip, async () => {
    const page = await editing();
    const saved = () => page.evaluate(() => dash.tabs.find((x) => x.id === work.id).widgets.map((w) => w.widget || w.id));
    const before = await saved();
    const add = async () => {
      await page.fill('#q', 'ship.hydrogen_fuel');
      await page.locator('#items .item', { hasText: 'Hydrogen' }).first().click();
      await page.waitForSelector('#items .lpick');
      return page.evaluate(() => picking);
    };
    const onBoard = (id) => page.evaluate((id) => work.widgets.some((w) => w.id === id) || Boolean(document.querySelector(`.grid-stack-item[gs-id="${id}"]`)), id);
    const saveIt = async () => {
      if (await page.evaluate(() => dirty())) await page.click('[data-do=save]');
      await page.waitForFunction(() => !dirty(), null, { timeout: 10000 });
    };
    // Right after Add: the pane says the widget is on the tab with its look, and offers Remove.
    const id = await add();
    const text = await page.textContent('#count');
    assert.match(text, /^Hydrogen.* is added with the .+ type\. Pick another type, or remove it\.$/, text);
    assert.equal(await page.locator('#items .lpick[aria-pressed=true] .lnow').count(), 1, 'the look in use is marked');
    await page.click('#lp-remove');
    assert.equal(await onBoard(id), false, 'removed from the post-add pane');
    assert.equal(await page.locator('#items .lpick').count(), 0, 'back to the list');
    await saveIt();
    assert.deepEqual(await saved(), before, 'the board is saved without it');
    // After a look is picked the widget pane has Remove too.
    const again = await add();
    await page.locator('#items .lpick[aria-pressed=false]').first().click();
    await page.waitForSelector('#p-remove');
    await page.click('#p-remove');
    assert.equal(await onBoard(again), false, 'removed from the widget pane');
    await saveIt();
    assert.deepEqual(await saved(), before);
    await page.close();
  });

  it('Reload opens a load report that names every refused player file and the shipped file not used, until closed', skip, async () => {
    const page = await editing();
    await page.click('#wff-reload');
    await page.waitForSelector('#load-report:not([hidden]) .lr-list');
    const report = () => page.evaluate(() => ({
      refused: [...document.querySelectorAll('#load-report .lr-list li:not(.fb)')].map((li) => [...li.children].map((c) => c.textContent)),
      fell: [...document.querySelectorAll('#load-report .lr-list li.fb')].map((li) => [...li.children].map((c) => c.textContent)),
      paths: [...document.querySelectorAll('#load-report .lr-folder [data-copy]')].map((b) => b.dataset.copy),
    }));
    const r = await report();
    const files = r.refused.map(([file]) => file);
    for (const f of ['widgets/broken-one/widget.json', 'widgets/broken-two/widget.json', 'widgets/broken-three.json', 'widgets/broken-four.json', 'catalog/values.json']) assert.ok(files.includes(f), `${f} in ${files.join(', ')}`);
    for (const [, at, why] of r.refused) assert.ok(at && why, 'each line gives the place and the reason');
    const two = r.refused.find(([file]) => file === 'widgets/broken-two/widget.json');
    assert.match(two[2], /convert/i, 'a format 2 file says how to convert it');
    const four = r.refused.find(([file]) => file === 'widgets/broken-four.json');
    assert.match(`${four[1]} ${four[2]}`, /no\.such\.data/);
    assert.equal(r.fell.length, 1);
    const [file, at, why] = r.fell[0];
    assert.equal(file, 'shipped/format3/types.json');
    assert.ok(at, 'the place');
    assert.match(why, /JSON|comma|trailing|expected/i);
    assert.deepEqual(r.paths, [join(exeDir, 'shipped'), s.settings]);
    // Past the 5 s a notice lasts, the report is still open.
    await page.waitForTimeout(5500);
    assert.equal(await page.isVisible('#load-report'), true);
    await page.click('#load-report [data-lr=close]');
    assert.equal(await page.isVisible('#load-report'), false);
    await page.click('#wff-report');
    await page.waitForSelector('#load-report:not([hidden]) .lr-list');
    assert.deepEqual(await report(), r, 'Load report opens the same report again');
    await page.close();
  });

  it('Duplicate and edit writes a copy under a new id into the player folder, says where, and leaves the built-in', skip, async () => {
    const page = await editing();
    await page.locator('#items .item', { hasText: 'Landing gear' }).first().click();
    await page.locator('#items .lpick').first().click();
    await page.waitForSelector('#p-dup2');
    await page.click('#p-dup2');
    await page.waitForSelector('#dlg[open]');
    const file = join(s.settings, 'widgets/gear-copy.json');
    assert.equal(await page.textContent('#dlg-title'), 'Copy made');
    assert.equal(await page.textContent('#dlg .dpath'), file);
    const copy = JSON.parse(readFileSync(file, 'utf8'));
    const mine = copy.widgets && copy.widgets['gear-copy'];
    assert.deepEqual([copy.format, Boolean(mine), mine && mine.name, mine && mine.data], [3, true, 'Landing gear copy', 'gear']);
    assert.deepEqual([readdirSync(join(exeDir, 'shipped/widgets')), readdirSync(join(exeDir, 'shipped/format3'))], [[], ['types.json']], 'nothing written beside the exe');
    await page.waitForFunction(() => entry3('gear-copy') && entry3('gear').source === 'built-in');
    await page.click('#dlg-buttons .primary');
    await page.waitForFunction(() => work.widgets.find((w) => w.id === selected).widget === 'gear-copy');
    // A second copy takes the next free id.
    await page.click('#p-dup2');
    await page.waitForSelector('#dlg[open]');
    assert.equal(await page.textContent('#dlg .dpath'), join(s.settings, 'widgets/gear-copy-copy.json'));
    await page.click('#dlg-buttons .btn:not(.primary)');
    await page.close();
  });
});

describe('Reload files: every JSON file again, on every open board (Rust service)', () => {
  let s, exeDir, hp;
  before(async () => {
    if (!chromium) return;
    const root = join(dir, 'reload');
    exeDir = join(root, 'exe');
    mkdirSync(join(exeDir, 'shipped/format3'), { recursive: true });
    mkdirSync(join(exeDir, 'shipped/widgets'), { recursive: true });
    copyFileSync(BIN, join(exeDir, 'hardpoint-service'));
    hp = join(root, 'config/hardpoint');
    mkdirSync(hp, { recursive: true });
    s = await startServer(root, rec, [], join(exeDir, 'hardpoint-service'));
  });
  after(async () => { await stop(s); });

  const shown = (page) => page.evaluate(() => ({
    ejectHolds: isConfirm('v_eject'),
    speed: cat.values.find((v) => v.id === 'ship.speed').label,
    weapons: (entry3('list.weapons') || {}).slot?.short,
    // A type in the player's types.json (format 3 has no shipped types beside the exe).
    pushSize: (W3.f3.types['my-push'] || {}).size || null,
  }));
  // A clean Reload is a short notice; the report stays shut.
  const reload = async (page) => {
    await page.click('[data-do=edit]');
    await page.click('[data-do=pane-add]');
    await page.click('#wff-reload');
    await page.waitForFunction(() => /^Reloaded \d+ files$/.test($('notice').textContent) && $('notice').style.display === 'block');
    assert.equal(await page.isVisible('#load-report'), false, 'a clean Reload opens no report');
  };

  it('a hold key, a value, a list and a look changed beside the exe and in the player folder show on both boards; a typing mistake keeps the last good', skip, async () => {
    const a = await open(s);
    const b = await open(s);
    await b.waitForFunction(() => W3 && cat);
    assert.deepEqual(await shown(b), { ejectHolds: true, speed: 'Speed', weapons: 'WPNS', pushSize: null });

    const shippedActions = JSON.parse(readFileSync(join(ROOT, 'pages/format3/actions.json'), 'utf8'));
    shippedActions.data['ship.speed'].label = 'Airspeed';
    shippedActions.data.weapons.short = 'GUNS';
    const guns = JSON.stringify(shippedActions, null, 1);
    writeFileSync(join(exeDir, 'shipped/format3/actions.json'), guns);
    // A widget's words and an action's hold are actions.json's in format 3: the player's file
    // renames the list's short word and lets go of the eject's hold.
    writeFileSync(join(hp, 'actions.json'), JSON.stringify({ format: 3, actions: { v_eject: { hold: false } }, data: { weapons: { short: 'GUNS' } } }));
    const push = JSON.parse(readFileSync(join(ROOT, 'pages/format3/types.json'), 'utf8')).types['push-round'];
    writeFileSync(join(hp, 'types.json'), JSON.stringify({ format: 3, types: { 'my-push': { ...push, size: [3, 3] } } }));

    await reload(a);
    const changed = { ejectHolds: false, speed: 'Airspeed', weapons: 'GUNS', pushSize: [3, 3] };
    for (const page of [a, b]) {
      await page.waitForFunction(() => !isConfirm('v_eject') && W3.f3.types['my-push'] && W3.f3.types['my-push'].size[0] === 3);
      assert.deepEqual(await shown(page), changed);
    }

    writeFileSync(join(exeDir, 'shipped/format3/actions.json'), guns.replace('"short": "GUNS"', '"short": "GUNS",,'));
    await a.click('#wff-reload');
    await a.waitForSelector('#load-report:not([hidden]) .lr-list li.fb');
    const fell = await a.$$eval('#load-report .lr-list li.fb', (lis) => lis.map((li) => [...li.children].map((c) => c.textContent)));
    assert.equal(fell.length, 1);
    assert.equal(fell[0][0], 'shipped/format3/actions.json');
    assert.match(fell[0][2], /does not read/);
    assert.match(fell[0][2], /the last good version is in use/);
    assert.deepEqual(await shown(b), changed, 'the last good actions file stays in use');
    await a.close();
    await b.close();
  });
});

describe('press type images on the board: a single press, and PNG and WebP pictures (Rust service, fake game)', () => {
  let s, game, hp;
  const PRESSED_MS = 600;
  before(async () => {
    if (!chromium) return;
    const { grpc, loadTelemetryService } = await import('./lib/game.mjs');
    game = { triggers: [] };
    const server = new grpc.Server();
    server.addService(loadTelemetryService().service, {
      TelemetryStream(call) {
        const timer = setInterval(() => !call.cancelled && call.write({ vehicle: { state: { name: 'Test ship', master_mode: { mode: 'VEHICLE_MASTER_MODE_NAVIGATION' } } } }), 50);
        call.on('cancelled', () => clearInterval(timer));
        call.on('close', () => clearInterval(timer));
      },
      ListTriggerableActions(_call, callback) { callback(null, { actions: [{ action_name: 'v_invoke_ping', category: 'test', holdable: false }] }); },
      TriggerGameAction(call, callback) { game.triggers.push(call.request.action_name); callback(null, { status: 'TRIGGER_GAME_ACTION_STATUS_OK' }); },
    });
    const port = await new Promise((res, rej) => server.bindAsync('127.0.0.1:0', grpc.ServerCredentials.createInsecure(), (e, p) => (e ? rej(e) : res(p))));
    game.stop = () => new Promise((r) => server.tryShutdown(() => r()));
    const root = join(dir, 'tap');
    const config = join(root, 'config');
    hp = join(config, 'hardpoint');
    // A dropped player type: a momentary tap whose released state draws a square and whose pressed
    // state a circle, each as the state's own drawing, with no formula in the type. Its press area
    // holds the pressed step for PRESSED_MS.
    mkdirSync(join(hp, 'widgets/lamp'), { recursive: true });
    const tapType = { kind: 'basic', name: 'Tap', fits: ['action'], size: [2, 2], drawing: { layers: [], press: [{ id: 'push', x: 0, y: 0, w: 'W', h: 'H', state: 'next', steps: { pressed: PRESSED_MS } }] },
      states: { released: { action: null, drawing: [{ type: 'rect', x: 4, y: 4, w: 'W - 8', h: 'H - 8' }] }, pressed: { action: true, drawing: [{ type: 'circle', cx: 'W / 2', cy: 'H / 2', r: 'H / 3' }] } } };
    // A lamp drawn by a PNG and a WebP picture, each the image of one state of a latch.
    const lampType = { kind: 'basic', name: 'Lamp', fits: ['action'], size: [2, 2], drawing: { images: { 'lamp-dark': 'dark.webp', 'lamp-lit': 'lit.png' }, layers: [] },
      latch: true, states: { dark: { action: true, image: 'lamp-dark' }, lit: { action: true, image: 'lamp-lit' } } };
    writeFileSync(join(hp, 'types.json'), JSON.stringify({ format: 3, types: { 'tap-type': tapType, 'lamp-type': lampType } }));
    const mine = (id, name, type) => ({ name, category: 'Mine', theme: 'default', data: 'v_invoke_ping', types: { [id]: { type } }, default: id });
    writeFileSync(join(hp, 'widgets/tap.json'), JSON.stringify({ format: 3, widgets: { tap: mine('tap', 'Tap', 'tap-type') } }));
    // Both lamp states take an action, so the widget names it for each.
    const lamp = mine('lamp', 'Lamp', 'lamp-type');
    lamp.types.lamp.states = { dark: { action: 'v_invoke_ping' }, lit: { action: 'v_invoke_ping' } };
    writeFileSync(join(hp, 'widgets/lamp.json'), JSON.stringify({ format: 3, widgets: { lamp } }));
    // A lamp drawn by a PNG and a WebP picture, made by the browser's own encoder.
    const maker = await browser.newPage();
    const picture = (type, colour) => maker.evaluate(([t, c]) => {
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 64;
      const g = canvas.getContext('2d');
      g.fillStyle = c;
      g.beginPath(); g.arc(32, 32, 28, 0, 2 * Math.PI); g.fill();
      return canvas.toDataURL(t).split(',')[1];
    }, [type, colour]);
    writeFileSync(join(hp, 'widgets/lamp/lit.png'), Buffer.from(await picture('image/png', '#ffcc00'), 'base64'));
    const webp = Buffer.from(await picture('image/webp', '#404040'), 'base64');
    assert.equal(webp.subarray(8, 12).toString(), 'WEBP');
    writeFileSync(join(hp, 'widgets/lamp/dark.webp'), webp);
    await maker.close();
    const env = { ...process.env, SC_GAME_ADDRESS: `127.0.0.1:${port}`, XDG_CONFIG_HOME: config, APPDATA: config, SC_CONTROL_BUS_FILE: join(root, 'bus.json') };
    const proc = spawn(BIN, ['--port', '0'], { env, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    proc.stderr.on('data', (d) => (out += d));
    const dashPort = await new Promise((res, rej) => {
      proc.stdout.on('data', (d) => { out += d; const m = out.match(/dashboard: http:\/\/127\.0\.0\.1:(\d+)\/dash/); if (m) res(Number(m[1])); });
      proc.once('exit', (c) => rej(new Error(`exited ${c}: ${out}`)));
      setTimeout(() => rej(new Error(`did not start: ${out}`)), 15000);
    });
    s = { proc, url: `http://127.0.0.1:${dashPort}` };
  });
  after(async () => { await stop(s); if (game) await game.stop(); });

  it('a press draws tap-down at once and tap-up again after the press area\'s pressed step, with no formula in the type', skip, async () => {
    const page = await open(s, '/dash', { width: 1440, height: 900 });
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && entry3('tap'));
    const problems = await page.evaluate(() => new Promise((res) => {
      const tab = { ...shown(), widgets: [{ id: 'tp', kind: 'widget', widget: 'tap', look: 'tap', x: 0, y: 0, w: 2, h: 2 }] };
      send({ type: 'dash.saveTab', tab }, res);
    }));
    assert.deepEqual(problems, []);
    const item = '.grid-stack-item[gs-id="tp"]';
    await page.waitForSelector(`${item} svg circle`, { state: 'attached' });
    // Which group is drawn: the one whose shape has no hidden ancestor.
    const drawn = () => page.evaluate((sel) => {
      const tile = document.querySelector(sel);
      const on = (q) => [...tile.querySelectorAll(q)].some((e) => !e.closest('[display="none"]'));
      return { up: on('svg rect'), down: on('svg circle') };
    }, item);
    // The tile redraws on the next frame after the press state arrives.
    await page.waitForFunction((sel) => ![...document.querySelectorAll(`${sel} svg circle`)].some((e) => !e.closest('[display="none"]')), item, { timeout: 2000 }).catch(() => {});
    assert.deepEqual(await drawn(), { up: true, down: false }, 'null\'s image before the press');
    const box = await page.locator(item).boundingBox();
    const n = game.triggers.length;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await page.waitForFunction((sel) => [...document.querySelectorAll(`${sel} svg circle`)].some((e) => !e.closest('[display="none"]')), item, { timeout: 2000 });
    const at = Date.now();
    for (let i = 0; i < 40 && game.triggers.length === n; i++) await page.waitForTimeout(50);
    assert.deepEqual(game.triggers.slice(n), ['v_invoke_ping'], 'the press fired its action');
    assert.deepEqual(await drawn(), { up: false, down: true }, 'the pressed image right after the press');
    await shot(page, 'px-single-press-down.png');
    await page.waitForFunction((sel) => [...document.querySelectorAll(`${sel} svg rect`)].some((e) => !e.closest('[display="none"]')), item, { timeout: PRESSED_MS + 2000 });
    const held = Date.now() - at;
    assert.ok(held >= PRESSED_MS - 150, `tap-down shown ${held} ms`);
    assert.deepEqual(await drawn(), { up: true, down: false }, 'null\'s image again after the pressed time');
    await page.close();
  });

  it('a port lock the game took lights LAST SENT in every window, the pressing one too', skip, async () => {
    const a = await open(s, '/dash', { width: 1440, height: 900 });
    await a.waitForFunction(() => typeof W3 !== 'undefined' && W3 && entry3('v_lock_all_ports'));
    const problems = await a.evaluate(() => new Promise((res) => {
      const tab = { ...shown(), widgets: [{ id: 'pl', kind: 'widget', widget: 'v_lock_all_ports', look: 'switch', x: 0, y: 0, w: 5, h: 2 }] };
      send({ type: 'dash.saveTab', tab }, res);
    }));
    assert.deepEqual(problems, []);
    const item = '.grid-stack-item[gs-id="pl"]';
    const b = await open(s, '/dash', { width: 1440, height: 900 });
    for (const page of [a, b]) await page.waitForFunction((sel) => document.querySelector(sel)?.innerText.includes('LAST SENT'), item, { timeout: 5000 });
    const lit = (page) => page.evaluate((sel) => document.querySelector(sel).innerText.includes('LOCKED'), item);
    assert.equal(await lit(a), false, 'nothing sent yet');
    const n = game.triggers.length;
    const box = await a.evaluate((sel) => {
      const el = [...document.querySelector(sel).querySelectorAll('*')].filter((e) => e.innerText && e.innerText.trim() === 'LOCK').pop();
      const r = el.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    }, item);
    await a.mouse.click(box.x, box.y);
    for (let i = 0; i < 40 && game.triggers.length === n; i++) await a.waitForTimeout(50);
    assert.deepEqual(game.triggers.slice(n), ['v_lock_all_ports']);
    // Past the press's own step, the light still shows the last command sent.
    await a.waitForTimeout(1500);
    for (const [name, page] of [['the pressing window', a], ['another window', b]]) {
      await page.waitForFunction((sel) => document.querySelector(sel).innerText.includes('LOCKED'), item, { timeout: 3000 }).catch(() => {});
      assert.equal(await lit(page), true, name);
    }
    await a.close();
    await b.close();
  });

  it('a type\'s PNG and WebP state pictures load from the widget\'s folder and the shown state\'s draws', skip, async () => {
    const page = await open(s, '/dash', { width: 1440, height: 900 });
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && entry3('lamp'));
    const problems = await page.evaluate(() => new Promise((res) => {
      const tab = { ...shown(), widgets: [{ id: 'lp', kind: 'widget', widget: 'lamp', look: 'lamp', x: 0, y: 0, w: 2, h: 2 }] };
      send({ type: 'dash.saveTab', tab }, res);
    }));
    assert.deepEqual(problems, []);
    const item = '.grid-stack-item[gs-id="lp"]';
    // The shown picture: its blob address and the file it was fetched from.
    const drawn = () => page.evaluate((sel) => {
      const tile = document.querySelector(sel);
      const on = [...tile.querySelectorAll('svg image')].filter((e) => !e.closest('[display="none"]'));
      return { shown: on.map((e) => e.getAttribute('href') || ''), note: tile.querySelector('.wff-pic')?.textContent ?? null };
    }, item);
    // Both pictures fetched, and the tile mounted again with them and drawn.
    await page.waitForFunction(() => [...pictures.values()].filter((p) => p.url).length === 2, null, { timeout: 5000 });
    await page.waitForFunction((sel) => {
      const on = [...document.querySelectorAll(`${sel} svg image`)].filter((e) => !e.closest('[display="none"]'));
      return on.length === 1 && (on[0].getAttribute('href') || '').startsWith('blob:');
    }, item, { timeout: 5000 });
    const dark = await drawn();
    assert.equal(dark.note, null, 'both pictures came');
    assert.equal(dark.shown.length, 1);
    const fetched = await page.evaluate(() => [...pictures.entries()].filter(([, p]) => p.url).map(([k, p]) => [k.replace(/^\d+/, ''), p.url]));
    assert.deepEqual(fetched.map(([k]) => k).sort(), ['/api/widgets/lamp/dark.webp', '/api/widgets/lamp/lit.png']);
    assert.equal(dark.shown[0], fetched.find(([k]) => k.endsWith('dark.webp'))[1], 'the WebP draws in the default state');
    const box = await page.locator(item).boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    const litUrl = fetched.find(([k]) => k.endsWith('lit.png'))[1];
    await page.waitForFunction(([sel, url]) => [...document.querySelectorAll(`${sel} svg image`)].some((e) => e.getAttribute('href') === url && !e.closest('[display="none"]')), [item, litUrl], { timeout: 3000 });
    assert.deepEqual((await drawn()).shown, [litUrl], 'the PNG draws once pressed');
    const statuses = await page.evaluate(async () => {
      const get = async (u) => (await fetch(u, { headers: { Authorization: `Bearer ${TOKEN}` } })).status;
      return [await get('/api/widgets/lamp/images/lit.png'), await get('/api/widgets/lamp/images/other.png'), await get('/api/widgets/tap/images/lit.png')];
    });
    assert.deepEqual(statuses, [200, 404, 404], 'only a picture the type names, from its widget\'s folder');
  });
});

describe('text boxes in a type: the widget pane offers what editable allows, and the board keeps the choices (Rust service)', () => {
  let s;
  // A format 3 text box placed by the engine: its centre (or its edge, with align) at [left, top] px on the type at its own size.
  const box = (id, name, left, top, size, more = {}) => ({ id, name, role: 'label', font: 'theme', placement_center: [left, top], size, ...more });
  const TYPES = {
    'two-box': { kind: 'basic', name: 'Two boxes', fits: ['number', 'action'], size: [3, 2], drawing: { layers: [] }, textBoxes: [
      box(1, 'Title', 72, 16, 11, { show: 'label', editable: { text: true, size: [8, 16], move: 12 } }),
      box(2, 'Note', 136, 80, 10, { align: 'right', default_text: 'BPM', editable: { text: true, size: [8, 14], move: 8 } }),
    ] },
    'two-box-b': { kind: 'basic', name: 'Two boxes, title only', fits: ['number'], size: [3, 2], drawing: { layers: [] }, textBoxes: [
      box(1, 'Title', 72, 60, 11, { show: 'label', editable: { text: true, size: [8, 16], move: 12 } }),
    ] },
    anchors: { kind: 'basic', name: 'Anchors', fits: ['number'], size: [3, 2], drawing: { layers: [] }, textBoxes: [
      box(1, 'Left', 12, 20, 12, { align: 'left', default_text: 'LEFT' }),
      box(2, 'Middle', 72, 48, 12, { default_text: 'MIDDLE' }),
      box(3, 'Right', 132, 76, 12, { align: 'right', default_text: 'RIGHT' }),
    ] },
  };
  before(async () => {
    if (!chromium) return;
    const root = join(dir, 'text-boxes');
    const hp = join(root, 'config/hardpoint');
    mkdirSync(join(hp, 'widgets'), { recursive: true });
    writeFileSync(join(hp, 'types.json'), JSON.stringify({ format: 3, types: TYPES }));
    // A held action of the player's own (v_eject holds in actions.json), with the two-box type.
    writeFileSync(join(hp, 'widgets/my-eject.json'), JSON.stringify({ format: 3, widgets: { 'my-eject': { name: 'My eject', category: 'Mine', data: 'v_eject', theme: 'default', types: { 'two-box': {} }, default: 'two-box' } } }));
    s = await startServer(root, rec);
  });
  after(async () => { await stop(s); });

  const editing = async (viewport) => {
    const page = await open(s, '/dash', viewport);
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && entry3('actor.heart_rate') && choiceOf3(entry3('actor.heart_rate'), 'two-box'));
    await page.click('[data-do=edit]');
    return page;
  };
  const place = (page, widget, look) => page.evaluate(([widget, look]) => {
    const e = entry3(widget);
    placeWidget3(e, choiceOf3(e, look));
    return selected;
  }, [widget, look]);
  const drawn = (page, id) => page.evaluate((id) => {
    const svg = document.querySelector(`.grid-stack-item[gs-id="${id}"] svg`);
    return Object.fromEntries([...svg.querySelectorAll('text[data-box]')].map((t) => {
      const b = t.getBBox();
      return [t.dataset.box, { x: b.x, y: b.y, w: b.width, h: b.height, size: parseFloat(t.style.fontSize), text: t.textContent }];
    }));
  }, id);
  const tileSize = (page, id) => page.evaluate((id) => { const v = document.querySelector(`.grid-stack-item[gs-id="${id}"] svg`).viewBox.baseVal; return [v.width, v.height]; }, id);
  const choices = (page, id) => page.evaluate((id) => work.widgets.find((w) => w.id === id).boxes || null, id);

  // The box a drawn text belongs to: `data-box` names it as the engine reads it (text.<id>).
  const at = (d, id) => d[`text.${id}`] || d[id];

  it('a player type with two text boxes and edit ranges shows their controls, and the controls stay in range', skip, async () => {
    const page = await editing();
    const id = await place(page, 'actor.heart_rate', 'two-box');
    assert.equal(await page.locator('#props .tb-box').count(), 2);
    assert.deepEqual(await page.$$eval('#props [data-tb-size]', (els) => els.map((e) => [e.dataset.tbSize, e.min, e.max, e.value])), [['1', '8', '16', '11'], ['2', '8', '14', '10']]);
    assert.equal(await page.locator('#props [data-tb-text]').count(), 2);
    await page.fill('#props [data-tb-size="1"]', '99');
    await page.dispatchEvent('#props [data-tb-size="1"]', 'change');
    assert.equal(await page.inputValue('#props [data-tb-size="1"]'), '16');
    await page.fill('#props [data-tb-size="2"]', '1');
    await page.dispatchEvent('#props [data-tb-size="2"]', 'change');
    assert.equal(await page.inputValue('#props [data-tb-size="2"]'), '8');
    for (let i = 0; i < 15; i++) await page.click('#props [data-tb-nudge="1"][data-dx="1"]');
    for (let i = 0; i < 10; i++) await page.click('#props [data-tb-nudge="2"][data-dy="-1"]');
    await page.fill('#props [data-tb-text="2"]', 'BEATS');
    assert.deepEqual(await choices(page, id), { 1: { size: 16, offset: [12, 0] }, 2: { size: 8, offset: [0, -8], text: 'BEATS' } });
    await page.waitForFunction((id) => [...document.querySelectorAll(`.grid-stack-item[gs-id="${id}"] text[data-box]`)].some((t) => t.textContent === 'BEATS'), id);
    const [W, H] = await tileSize(page, id);
    const title = at(await drawn(page, id), 1);
    assert.ok(Math.abs(title.size - Math.max(16 * Math.min(W / 144, H / 96), 11)) < 0.05, JSON.stringify(title));
    assert.ok(Math.abs(title.x + title.w / 2 - (72 + 12) * (W / 144)) < 1, JSON.stringify(title));
    await page.close();
  });

  it('a saved offset and size come back after Reload, and after a type change to a type with the same box id', skip, async () => {
    const page = await editing();
    const id = await place(page, 'actor.heart_rate', 'two-box');
    await page.fill('#props [data-tb-size="1"]', '14');
    await page.dispatchEvent('#props [data-tb-size="1"]', 'change');
    for (let i = 0; i < 3; i++) await page.click('#props [data-tb-nudge="1"][data-dy="1"]');
    await page.fill('#props [data-tb-size="2"]', '12');
    await page.dispatchEvent('#props [data-tb-size="2"]', 'change');
    const want = { 1: { size: 14, offset: [0, 3] }, 2: { size: 12 } };
    assert.equal(await page.evaluate(() => save()), true);
    await page.click('[data-do=pane-add]');
    await page.click('#wff-reload');
    await page.waitForFunction(() => /^Reloaded /.test($('notice').textContent) || !$('load-report').hidden);
    await page.reload();
    await page.waitForFunction((id) => typeof dash !== 'undefined' && dash && W3 && W3.f3 && serverTab(currentId) && serverTab(currentId).widgets.some((w) => w.id === id), id);
    assert.deepEqual(await page.evaluate((id) => serverTab(currentId).widgets.find((w) => w.id === id).boxes, id), want);
    await page.click('[data-do=edit]');
    await page.evaluate((id) => { selected = id; renderPane(); }, id);
    assert.equal(await page.inputValue('#props [data-tb-size="1"]'), '14');
    assert.match(await page.textContent('#props [data-tb="1"] .tb-at'), /Moved 0 across, 3 down/);
    await page.selectOption('#p-look2', 'two-box-b');
    assert.deepEqual(await choices(page, id), { 1: want[1] }, 'the title is kept, the note the new type lacks is not');
    assert.equal(await page.inputValue('#props [data-tb-size="1"]'), '14');
    await page.waitForFunction((id) => document.querySelector(`.grid-stack-item[gs-id="${id}"] text[data-box]`), id);
    const [W, H] = await tileSize(page, id);
    const d = await drawn(page, id);
    assert.ok(Math.abs(at(d, 1).size - Math.max(14 * Math.min(W / 144, H / 96), 11)) < 0.05, JSON.stringify(d));
    assert.equal(at(d, 2), undefined);
    await page.close();
  });

  // In-page mounts of a type, measured on the drawn SVG: a box's anchor and its centre line.
  const measured = (page, look, sizes) => page.evaluate(async ([look, sizes]) => {
    const e = entry3('actor.heart_rate');
    const c = choiceOf3(e, look);
    const r = HP_WIDGETS.compileType(model3(e, c), {});
    const host = { options: {}, icon: () => null, enabled: () => false, holds: () => false, readOnly: () => false, firstDraw: () => {}, describe: () => '', stopped: () => {}, titlePre: '', labelStep: 0, fit: () => {}, send: () => {} };
    const out = [];
    for (const [W, H, cell] of sizes) {
      const view = HP_WIDGETS.mount(r.widget, host);
      const box = document.createElement('div');
      Object.assign(box.style, { position: 'fixed', left: '0', top: '0', width: `${W}px`, height: `${H}px` });
      box.appendChild(view.el);
      document.body.appendChild(box);
      view.update(vals, { W, H, cell, pad: cell / 8, fs: fsNow() });
      for (let i = 0; i < 100 && view.el.querySelectorAll('text[data-box]').length < typeOf3(c).textBoxes.length; i++) await new Promise((res) => setTimeout(res, 20));
      out.push(Object.fromEntries([...view.el.querySelectorAll('text[data-box]')].map((t) => {
        const b = t.getBBox();
        return [t.dataset.box.replace(/^text\./, ''), { left: b.x / W, centre: (b.x + b.width / 2) / W, right: (b.x + b.width) / W, middle: (b.y + b.height / 2) / H, size: parseFloat(t.style.fontSize) }];
      })));
      view.destroy();
      box.remove();
    }
    return out;
  }, [look, sizes]);

  it('align left, centre and right anchor as described, measured on the drawn result', skip, async () => {
    const page = await editing();
    const [d] = await measured(page, 'anchors', [[144, 96, 48]]);
    const near = (a, b, tol, what) => assert.ok(Math.abs(a - b) <= tol, `${what}: ${a} against ${b}`);
    near(d[1].left * 144, 12, 1, 'left grows rightwards from its anchor');
    near(d[2].centre * 144, 72, 1, 'centre grows both ways');
    near(d[3].right * 144, 132, 1, 'right grows leftwards');
    for (const [k, top] of [[1, 20], [2, 48], [3, 76]]) near(d[k].middle * 96, top, 12 * 0.25, `box ${k} is centred on its top`);
    await page.close();
  });

  it('the same type at 48 and 96 px cells and at double width places its boxes at the same relative points', skip, async () => {
    const page = await editing();
    const [at48, at96, wide] = await measured(page, 'anchors', [[144, 96, 48], [288, 192, 96], [288, 96, 48]]);
    const near = (a, b, what) => assert.ok(Math.abs(a - b) <= 0.012, `${what}: ${a} against ${b}`);
    for (const [k, edge] of [[1, 'left'], [2, 'centre'], [3, 'right']]) {
      near(at96[k][edge], at48[k][edge], `box ${k} at 96 px cells`);
      near(at96[k].middle, at48[k].middle, `box ${k} at 96 px cells`);
      near(wide[k][edge], at48[k][edge], `box ${k} at double width`);
      near(wide[k].middle, at48[k].middle, `box ${k} at double width`);
      assert.equal(at96[k].size, 2 * at48[k].size);
    }
    await page.close();
  });

  it('a held action\'s name box offers a text field like any other, and the tile shows the text set', skip, async () => {
    const page = await editing();
    await page.waitForFunction(() => entry3('my-eject'));
    const id = await place(page, 'my-eject', 'two-box');
    assert.equal(await page.locator('#props [data-tb="1"] [data-tb-text]').count(), 1, 'a text field for the name');
    assert.equal(await page.locator('#props [data-tb="1"] [data-tb-size]').count(), 1, 'its size is the player\'s');
    assert.equal(await page.locator('#props [data-tb="2"] [data-tb-text]').count(), 1, 'a box of fixed text keeps its field');
    await page.evaluate((id) => { setTextBox(work.widgets.find((w) => w.id === id), '1', 'text', 'Party'); drawAll(); }, id);
    await page.waitForFunction((id) => [...document.querySelectorAll(`.grid-stack-item[gs-id="${id}"] text[data-box]`)].some((t) => t.textContent === 'Party'), id);
    assert.equal(at(await drawn(page, id), 1).text, 'Party');
    await page.close();
  });
});

describe('the editor panes: one at a time, choices only (Rust service)', () => {
  let s;
  // A board saved with "Press does" on the widgets' keys, and a 0.4.1 native NAV / SCM key.
  const key = (id, widget, x, does) => ({ id, kind: 'widget', widget, x, y: 0, w: 3, h: 3, look: 'action-button', options: { does } });
  const saved = { schemaVersion: 5, active: 'generic', switchOnShipChange: false, dashboards: [{ id: 'generic', name: 'Generic', tabs: [{ id: 'main', name: 'Ship', rows: 12, widgets: [
    key('deploy', 'gear', 0, 'on'), key('nav', 'master_mode', 3, 'nav'), key('flip', 'gear', 6, 'toggle'),
    { id: 'scm', kind: 'action', x: 9, y: 0, w: 3, h: 3, bind: { kind: 'action', id: 'v_master_mode_set_scm' }, look: 'square' },
    { id: 'hr', kind: 'widget', widget: 'actor.heart_rate', x: 12, y: 0, w: 3, h: 2, look: 'readout' },
  ] }] }] };
  before(async () => {
    if (!chromium) return;
    const root = join(dir, 'panes');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify(saved));
    s = await startServer(root, rec);
  });
  after(async () => { await stop(s); });

  const editing = async (viewport) => {
    const page = await open(s, '/dash', viewport);
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.entries.size > 0);
    await page.click('[data-do=edit]');
    await page.waitForSelector('#props [data-scope]');
    return page;
  };
  /** What the side pane shows: which part is on screen, and the ids of its visible fields. */
  const pane = (page) => page.evaluate(() => {
    const on = (el) => Boolean(el && el.offsetParent !== null && getComputedStyle(el).display !== 'none');
    const ids = (root) => [...root.querySelectorAll('input, select, button')].filter(on).map((el) => el.id || el.dataset.scope || el.dataset.t).filter(Boolean);
    return { props: on($('props')), palette: on($('palette')), ids: on($('props')) ? ids($('props')) : [], items: on($('palette')) ? $('items').children.length : 0 };
  });
  const TAB = ['t-name', 't-theme'];
  const ALL = ['d-theme', 'd-cell'];
  const has = (p, list) => list.some((id) => p.ids.includes(id));

  it('the panes never show together, and the dashboard pane never shows tab and dashboard settings together', skip, async () => {
    const page = await editing({ width: 1440, height: 900 });
    let p = await pane(page);
    assert.deepEqual([p.props, p.palette], [true, false], 'the dashboard pane opens first');
    assert.ok(has(p, TAB) && !has(p, ALL), `This tab: ${p.ids}`);
    assert.equal(await page.textContent('#props h2'), 'This tab');
    await page.click('[data-scope=all]');
    p = await pane(page);
    assert.ok(has(p, ALL) && !has(p, TAB), `All tabs: ${p.ids}`);
    assert.equal(await page.textContent('#props h2'), 'All tabs');
    await page.click('[data-do=pane-add]');
    p = await pane(page);
    assert.deepEqual([p.props, p.palette], [false, true], 'the add pane alone');
    assert.ok(p.items > 0);
    await page.click('.grid-stack-item[gs-id="hr"]');
    p = await pane(page);
    assert.deepEqual([p.props, p.palette], [true, false], 'the widget pane alone');
    assert.ok(p.ids.includes('p-look2') && !has(p, [...TAB, ...ALL, 'd-cargo']), `no dashboard or tab setting with a widget: ${p.ids}`);
    await page.click('[data-do=pane-dash]');
    p = await pane(page);
    assert.ok(!p.ids.includes('p-look2') && !p.palette && (has(p, TAB) !== has(p, ALL)), `${p.ids}`);
    assert.equal(await page.evaluate(() => selected), null, 'the widget pane closed');
    await page.close();
  });

  it('the add pane never shares a pane with a widget\'s settings', skip, async () => {
    const page = await editing({ width: 1440, height: 900 });
    await page.click('.grid-stack-item[gs-id="hr"]');
    await page.click('[data-do=pane-add]');
    let p = await pane(page);
    assert.deepEqual([p.props, p.palette, await page.evaluate(() => selected)], [false, true, null], 'opening the add pane closes the widget pane');
    await page.locator('#items .item', { hasText: 'Landing gear' }).first().click();
    p = await pane(page);
    assert.deepEqual([p.props, p.palette], [false, true], 'choosing a look stays in the add pane');
    await page.locator('#items .lpick').first().click();
    p = await pane(page);
    assert.deepEqual([p.props, p.palette], [true, false], 'the new widget\'s settings, in their own pane');
    assert.ok(p.ids.includes('p-look2'));
    await page.click('#p-deselect');
    p = await pane(page);
    assert.deepEqual([p.props, p.palette], [false, true], 'Close goes back to the add list');
    await page.close();
  });

  it('the widget pane offers no data path, action, press type or "Press does" control for any widget kind', skip, async () => {
    const page = await editing({ width: 1440, height: 900 });
    const seen = await page.evaluate(() => {
      const out = { panes: 0, kinds: new Set(), bad: [] };
      const look = (w) => {
        work.widgets.push(w);
        selected = w.id;
        renderPane();
        out.panes++;
        out.kinds.add(w.kind === 'widget' ? `widget:${(entry3(w.widget) || {}).type}` : w.kind);
        for (const el of $('props').querySelectorAll('select, input, textarea')) {
          // The label's own words, not the choices inside it.
          const label = [...((el.closest('label') || {}).childNodes || [])].filter((x) => x.nodeType === 3).map((x) => x.textContent).join('');
          if (['p-bind', 'p-does', 'p-hold'].includes(el.id) || /shows|press does|data|action|press type|side|hold|fires|sends/i.test(label)) out.bad.push(`${w.kind} ${w.widget || w.bind.id} ${w.look}: ${el.id || label.trim()}`);
        }
        work.widgets.pop();
      };
      let n = 0;
      // Every entry the add list offers, and the kinds a saved board may still hold that a widget took in.
      const kept = Object.keys(meta.kinds).filter((k) => k !== 'widget' && meta.kinds[k].binds.length === 1 && FIXED[meta.kinds[k].binds[0]]).map((k) => ({ kind: k, bind: { kind: meta.kinds[k].binds[0] } }));
      // A saved board may still hold the native kinds the add list now offers as widgets.
      const saved = [{ kind: 'action', bind: { kind: 'action', id: 'v_eject' } }, { kind: 'lamp', bind: { kind: 'toggle', id: 'gear' } },
        { kind: 'readout', bind: { kind: 'value', id: 'actor.heart_rate' } }, { kind: 'toggle', bind: { kind: 'toggle', id: 'gear' } },
        // Every shipped format 1 file is a look of a widget now; a board may still hold one, as it may a player's own file.
        { kind: 'file', bind: { kind: 'file', id: 'doors' }, look: 'file' }];
      for (const it of [...paletteItems().filter((x) => x.kind !== 'widget'), ...kept, ...saved]) {
        const k = meta.kinds[it.kind];
        look({ id: `probe-${n++}`, kind: it.kind, x: 0, y: 0, w: (it.size || k.size).w, h: (it.size || k.size).h, bind: clone(it.bind), look: it.look || k.looks[0] });
      }
      for (const e of W3.entries.values()) for (const l of e.looks) look({ id: `probe-${n++}`, kind: 'widget', widget: e.id, x: 0, y: 0, w: l.size[0], h: l.size[1], look: l.name, bind: { kind: 'widget', id: e.id } });
      selected = null;
      renderPane();
      return { panes: out.panes, kinds: [...out.kinds].sort(), bad: out.bad };
    });
    assert.deepEqual(seen.bad, []);
    for (const k of ['action', 'file', 'lamp', 'mode', 'ports', 'readout', 'toggle', 'widget:sequence', 'widget:action', 'widget:list', 'widget:mode', 'widget:number', 'widget:switch']) assert.ok(seen.kinds.includes(k), `${k} in ${seen.kinds}`);
    assert.ok(seen.panes > 100, String(seen.panes));
    // What a widget reads and presses shows as text.
    await page.click('.grid-stack-item[gs-id="deploy"]');
    assert.match(await page.textContent('#props'), /ShowsLanding gear \(Ship\)/);
    assert.match(await page.textContent('#props'), /Presses[^]*Deploy/i);
    await page.close();
  });

  it('a saved board using "Press does" opens with the matching look and presses the same', skip, async () => {
    const page = await open(s, '/dash', { width: 1440, height: 900 });
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.entries.size > 0 && cat);
    const got = await page.evaluate(() => dash.tabs[0].widgets.filter((w) => ['deploy', 'nav', 'flip', 'scm'].includes(w.id))
      .map((w) => ({ id: w.id, look: w.look, does: (w.options || {}).does, sends: ((p) => p.action || p.kind)(press3(w, 'send') || {}) })));
    assert.deepEqual(got, [
      { id: 'deploy', look: 'deploy-button', does: undefined, sends: 'v_deploy_landing_system' },
      { id: 'nav', look: 'set-nav-button', does: undefined, sends: 'v_master_mode_set_nav' },
      // A look's own press flips the gear from its reading ("is": "next"), as format 2 did.
      { id: 'flip', look: 'action-button', does: undefined, sends: 'flip' },
      { id: 'scm', look: 'set-scm-button', does: undefined, sends: 'v_master_mode_set_scm' },
    ]);
    await page.close();
  });
});

describe('broken tiles and theme files: a file mistake shows on the tile that uses it (Rust service)', () => {
  let s, exeDir, hp;
  // The player's types.json holds the type the widget draws with: a copy of the shipped readout.
  const LOOK_FILE = 'types.json';
  const readout = () => JSON.parse(readFileSync(join(ROOT, 'pages/format3/types.json'), 'utf8')).types.readout;
  const lookPack = () => JSON.stringify({ format: 3, types: { 'my-readout': readout() } });
  before(async () => {
    if (!chromium) return;
    const root = join(dir, 'broken');
    exeDir = join(root, 'exe');
    mkdirSync(join(exeDir, 'shipped/widgets'), { recursive: true });
    mkdirSync(join(exeDir, 'shipped/themes'), { recursive: true });
    copyFileSync(BIN, join(exeDir, 'hardpoint-service'));
    hp = join(root, 'config/hardpoint');
    mkdirSync(join(hp, 'widgets'), { recursive: true });
    writeFileSync(join(hp, LOOK_FILE), lookPack());
    writeFileSync(join(hp, 'widgets/my-pulse.json'), JSON.stringify({ format: 3, widgets: { 'my.pulse': { name: 'My pulse', category: 'Mine', theme: 'default', data: 'actor.heart_rate', types: { big: { type: 'my-readout' } }, default: 'big' } } }));
    s = await startServer(root, rec, [], join(exeDir, 'hardpoint-service'));
  });
  after(async () => { await stop(s); });

  const reloadOn = async (page) => {
    await page.evaluate(() => { $('notice').textContent = ''; });
    if (!(await page.isVisible('[data-do=pane-add]'))) await page.click('[data-do=edit]');
    if (!(await page.isVisible('#wff-reload'))) await page.click('[data-do=pane-add]');
    await page.click('#wff-reload');
    await page.waitForFunction(() => /^Reloaded /.test($('notice').textContent));
  };
  const tile = (page, id) => page.evaluate((id) => {
    const el = document.querySelector(`.grid-stack-item[gs-id="${id}"] .grid-stack-item-content`) || grid.engine.nodes.find((n) => n.id === id)?.el?.querySelector('.grid-stack-item-content');
    const b = el && el.querySelector('.wff.broken');
    const k = el && el.querySelector('.brk-kept');
    const w = dash.tabs.flatMap((t) => t.widgets).find((x) => x.id === id);
    return {
      broken: b ? [...b.querySelectorAll('.wff-msg > *')].map((c) => c.textContent) : null,
      title: b ? b.title : null,
      kept: k ? [k.textContent, k.title] : null,
      view: !!(el && el.querySelector('.wff:not(.broken), svg')),
      place: w && [w.x, w.y, w.w, w.h, w.look, w.widget, JSON.stringify(w.options || null)],
    };
  }, id);

  it('a types file missing, not JSON or failing its checks shows BROKEN with the file and reason on every board; fixed and reloaded, the tile is back in place', skip, async () => {
    const a = await open(s);
    await a.waitForFunction(() => W3 && entry3('my.pulse'));
    await a.click('[data-do=edit]');
    const id = await a.evaluate(() => {
      const e = entry3('my.pulse');
      placeWidget3(e, e.looks.find((l) => l.name === 'big'));
      work.widgets.find((w) => w.id === selected).options = { label: 'Mine' };
      save();
      return selected;
    });
    await a.waitForFunction((id) => dash.tabs.some((t) => t.widgets.some((w) => w.id === id)), id);
    const b = await open(s);
    await b.waitForFunction((id) => W3 && entry3('my.pulse') && document.querySelector(`[gs-id="${id}"]`), id);
    const good = await tile(b, id);
    assert.equal(good.broken, null);
    assert.equal(good.view, true);

    const cases = [
      ['not JSON', '{ "format": 3,', /JSON/],
      ['failing its checks', JSON.stringify({ format: 3, types: { 'my-readout': { ...readout(), kind: 'bogus' } } }), /basic or sequence/],
    ];
    for (const [what, text, why] of cases) {
      writeFileSync(join(hp, LOOK_FILE), text);
      await reloadOn(a);
      await a.waitForSelector('#load-report:not([hidden])');
      const line = await a.$$eval('#load-report .lr-list li:not(.fb)', (lis, f) => lis.map((li) => [...li.children].map((c) => c.textContent)).find(([file]) => file === f), LOOK_FILE);
      assert.ok(line, `${what}: a report line for the look file`);
      await a.click('#load-report [data-lr=close]');
      for (const page of [a, b]) {
        await page.waitForFunction((id) => document.querySelector(`[gs-id="${id}"] .wff.broken`), id);
        const t = await tile(page, id);
        assert.equal(t.broken[0], 'BROKEN', what);
        assert.equal(t.broken[1], LOOK_FILE, what);
        assert.match(t.broken[2], why, what);
        assert.ok(t.title.includes(LOOK_FILE) && t.title.includes(line[2]), `${what}: hover names the file and the report's reason: ${t.title} / ${line}`);
        assert.equal(t.view, false, `${what}: no view, so no presses`);
        assert.deepEqual(t.place, good.place, `${what}: the tile keeps its place and settings`);
      }
      if (what === 'not JSON') {
        await a.click(`[gs-id="${id}"]`);
        await a.waitForSelector('#props .brk-note');
        assert.match(await a.textContent('#props .brk-note'), new RegExp(`Broken: ${LOOK_FILE.replace(/[./]/g, '\\$&')}`));
        const refused = await a.evaluate(() => new Promise((res) => send({ type: 'widget.press', widget: 'my.pulse', look: 'big', press: 'x' }, (r) => res(r))));
        assert.equal(refused.ok, false);
        assert.match(refused.message, /my\.pulse/);
      }
    }
    // With the file gone, the widget names the type it can no longer find, in its own file.
    rmSync(join(hp, LOOK_FILE), { force: true });
    await reloadOn(a);
    for (const page of [a, b]) {
      await page.waitForFunction((id) => document.querySelector(`[gs-id="${id}"] .wff.broken`), id);
      const t = await tile(page, id);
      assert.equal(t.broken[0], 'BROKEN', 'missing');
      assert.equal(t.broken[1], 'widgets/my-pulse.json', 'missing');
      assert.match(t.broken[2], /my-readout/, 'missing');
      assert.deepEqual(t.place, good.place, 'missing: the tile keeps its place and settings');
    }
    await a.waitForSelector('#load-report:not([hidden])');
    await a.click('#load-report [data-lr=close]');

    writeFileSync(join(hp, LOOK_FILE), lookPack());
    await reloadOn(a);
    for (const page of [a, b]) {
      await page.waitForFunction((id) => !document.querySelector(`[gs-id="${id}"] .wff.broken`), id);
      const t = await tile(page, id);
      assert.equal(t.view, true);
      assert.deepEqual(t.place, good.place, 'back unchanged');
    }
    assert.equal(await a.isVisible('#load-report'), false, 'clean again: no report');
    await a.close();
    await b.close();
  });

  it('a shipped types file with a mistake after it loaded marks its tiles "LAST GOOD", with the file on hover', skip, async () => {
    const a = await open(s);
    await a.waitForFunction(() => W3 && entry3('gear'));
    await a.click('[data-do=edit]');
    const id = await a.evaluate(() => {
      const e = entry3('gear');
      placeWidget3(e, choiceOf3(e, e.default) || e.looks[0]);
      save();
      return selected;
    });
    await a.waitForFunction((id) => dash.tabs.some((t) => t.widgets.some((w) => w.id === id)), id);
    // A good copy beside the exe loads first; then a typing mistake keeps that last good version.
    mkdirSync(join(exeDir, 'shipped/format3'), { recursive: true });
    writeFileSync(join(exeDir, 'shipped/format3/types.json'), readFileSync(join(ROOT, 'pages/format3/types.json'), 'utf8'));
    await reloadOn(a);
    writeFileSync(join(exeDir, 'shipped/format3/types.json'), '{ "format": 3,');
    await reloadOn(a);
    await a.waitForSelector('#load-report:not([hidden]) .lr-list li.fb');
    await a.click('#load-report [data-lr=close]');
    await a.waitForFunction((id) => document.querySelector(`[gs-id="${id}"] .brk-kept`), id);
    const t = await tile(a, id);
    assert.equal(t.broken, null);
    assert.equal(t.view, true, 'it still works');
    assert.equal(t.kept[0], 'LAST GOOD');
    assert.match(t.kept[1], /^Running on the last good version of shipped\/format3\/types\.json\. /);
    await a.click(`[gs-id="${id}"]`);
    await a.waitForSelector('#props .brk-note.kept');
    rmSync(join(exeDir, 'shipped/format3/types.json'));
    await reloadOn(a);
    await a.waitForFunction((id) => !document.querySelector(`[gs-id="${id}"] .brk-kept`), id);
    await a.close();
  });

  it('a theme edited beside the exe and one in the player folder show on an open board after Reload', skip, async () => {
    const a = await open(s);
    const bg = () => a.evaluate(() => getComputedStyle(document.body).getPropertyValue('--bg').trim().toLowerCase());
    const before = await bg();
    const rsi = JSON.parse(readFileSync(join(ROOT, 'pages/themes/rsi.json'), 'utf8'));
    rsi.colors.bg = '#102030';
    writeFileSync(join(exeDir, 'shipped/themes/rsi.json'), JSON.stringify(rsi));
    mkdirSync(join(hp, 'themes'), { recursive: true });
    writeFileSync(join(hp, 'themes/night.json'), JSON.stringify({ ...rsi, id: 'night', name: 'Night', colors: { ...rsi.colors, bg: '#040404' } }));
    await reloadOn(a);
    await a.waitForFunction(() => getComputedStyle(document.body).getPropertyValue('--bg').trim().toLowerCase() === '#102030');
    assert.notEqual(before, '#102030');
    const night = await a.evaluate(() => { const t = themeById('night'); return t && [t.name, t.file, isFileTheme('night')]; });
    assert.deepEqual(night, ['Night', 'themes/night.json', true]);
    await a.close();
  });
});

// A review probe found the shared Readout drew only its title for 81 of 94 values, because
// slot.tone was missing outside the page's scales. Every catalog value, switch and mode, in every
// look its add entry offers, with a reading and without.
// The load report's notes: a player can see an action not in actions.json, with
// its closest match, and a hold key that was dropped, though both files load.
describe('the load report shows notes under their own heading (Rust service)', () => {
  it('a made-up action and a stray hold key are notes, apart from refusals', skip, async () => {
    const root = join(dir, 'notes');
    const hp = join(root, 'config/hardpoint');
    mkdirSync(join(hp, 'widgets'), { recursive: true });
    writeFileSync(join(hp, 'widgets/my-typo.json'), JSON.stringify({ format: 3, widgets: { 'my.typo': { name: 'My typo', category: 'Mine', theme: 'default', hold: true, data: 'v_lock_all_door', types: { 'action-button': {} } } } }));
    const s = await startServer(root, rec);
    try {
      const page = await open(s, '/dash', { width: 1440, height: 900 });
      await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.entries.size > 0);
      await page.evaluate(() => openLoadReport());
      await page.waitForSelector('#load-report:not([hidden]) .lr-notes');
      const got = await page.evaluate(() => ({
        heads: [...document.querySelectorAll('#load-report h4')].map((h) => h.textContent),
        notes: [...document.querySelectorAll('#load-report .lr-notes li')].map((li) => li.textContent),
        refused: [...document.querySelectorAll('#load-report .lr-list li:not(.fb)')].map((li) => li.textContent),
      }));
      assert.ok(got.heads.some((h) => /^Notes \(\d+\)$/.test(h)), `a Notes heading: ${got.heads}`);
      const mine = got.notes.filter((n) => n.includes('my.typo'));
      assert.ok(mine.some((n) => /v_lock_all_door is not in actions\.json; it is sent as written \(did you mean v_lock_all_doors\?\)/.test(n)), `the closest match: ${mine}`);
      assert.ok(mine.some((n) => /"hold" key was dropped/.test(n)), `the dropped hold: ${mine}`);
      assert.ok(!got.refused.some((n) => n.includes('my.typo')), 'neither note is a refusal');
      await page.close();
    } finally {
      await stop(s);
    }
  });
});

describe('every catalog value, switch and mode in every type it is offered (Rust service)', () => {
  it('draws the reading when there is one and says no data when there is none', skip, async () => {
    const server = await startServer(join(dir, 'all-looks'), rec);
    try {
      const page = await open(server, '/dash', { width: 1440, height: 900 });
      await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.generated.length > 0);
      const got = await page.evaluate(async () => {
        const L = { W: 136, H: 88, cell: 48, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 }, mono: false, label: '', titlePre: '' };
        const link = { 'app.link': { text: 'LIVE', on: true, tone: 'ok' } };
        // Two different readings, so a look that draws its reading draws them differently.
        const readingOf = (s, k) => {
          if (s.type === 'switch' || s.type === 'mode') {
            const ps = s.type === 'switch' ? ['on', 'off'] : (s.positions || []).map((p) => p.name);
            const pos = ps[k % ps.length];
            return { values: {}, modes: { [s.of]: { position: pos, raw: pos.toUpperCase(), rawText: pos.toUpperCase(), spooled: true, freshness: 'fresh' } } };
          }
          // As the service sends it: a fraction only for a number the catalog gives one. A number
          // on a scale reads inside it, at its middle and a fifth of the way up, so a look that
          // shows the scaled reading draws the two differently.
          const sc = s.type === 'number' && window.HP_GAUGES.SCALES[s.of];
          const x = sc ? +(sc.min + (sc.max - sc.min) * (k ? 0.2 : 0.5)).toFixed(2) : k ? 20 : 50;
          const r = s.type === 'number' ? { text: String(x), value: x, tone: k ? 'warn' : '', ...(s.hasFraction ? { fraction: k ? 0.2 : 0.5 } : {}), lamp: k ? 'off' : 'on' }
            : s.type === 'flag' ? { text: k ? 'OFF' : 'ON', on: !k, tone: '', lamp: k ? 'off' : 'on' }
            : { text: k ? 'OTHER' : 'SHOWN', tone: '', lamp: k ? 'off' : 'on' };
          return { values: { [s.of]: r }, modes: {} };
        };
        // A panel gets a reading in every slot.
        const reading = (e, k) => {
          const parts = e.slot.slots ? Object.values(e.slot.slots).map((s) => readingOf(s, k)) : [readingOf(e.slot, k)];
          return { values: Object.assign({ ...link }, ...parts.map((p) => p.values)), modes: Object.assign({}, ...parts.map((p) => p.modes)), toggles: {} };
        };
        const none = { values: { ...link }, modes: {}, toggles: {} };
        const reads = /slot\.(value|text|on|lamp|fraction|tone|scaled|raw|movingTo)\b/;
        // A format 3 type as one drawing: the shared drawing it uses, with the type's own keys over it.
        const lookOf = (c) => {
          const t = typeOf3(c);
          if (!t) return null;
          const d = t.drawing && t.drawing.use ? { ...(W3.f3.drawings[t.drawing.use] || {}), ...t.drawing } : t.drawing || {};
          const presses = Boolean(d.press || d.pressEach || t.controls || Object.values(t.states || {}).some((st) => st && st.action === true));
          return { ...d, fits: t.fits, textBoxes: t.textBoxes, presses };
        };
        const drawn = (f) => JSON.stringify([f.state, f.layers]);
        // Rows and groups hand back their parts as kids.
        const flat = (layers) => layers.flatMap((l) => (Array.isArray(l.kids) ? [l, ...flat(l.kids)] : Array.isArray(l.items) ? flat(l.items) : [l]));
        // A bar look's fill: a painted rect with a width, beside its outline.
        const barFilled = (f) => flat(f.layers).some((l) => l.on && l.a && l.a.w > 0 && l.paint && l.paint.fill && l.paint.fill !== 'none');
        const bad = [];
        const SHOWN = ['number', 'flag', 'text', 'state', 'switch', 'mode'];
        // The shipped widgets with their own files, taken before want3 adds the generated ones.
        const filed = [...W3.entries.values()].filter((e) => !W3.generatedById.has(e.id) && e.slot && (SHOWN.includes(e.slot.type) || e.slot.slots));
        const all = [...W3.generated.filter((g) => SHOWN.includes(g[3]) || String(g[3]).startsWith('panel:')).map((g) => [g[0], g[3], 'generated']), ...filed.map((e) => [e.id, e.slot.type, 'file'])];
        let entries = 0, looks = 0, files = 0, withReading = 0;
        for (const [id, type, from] of all) {
          const e = await want3(id);
          if (!e) { bad.push(`${id}: no entry`); continue; }
          if (from === 'file') files++; else entries++;
          for (const c of e.looks) {
            looks++;
            const look = lookOf(c);
            let r = null;
            try { r = look && HP_WIDGETS.compileType(model3(e, c), {}); } catch (err) { bad.push(`${id} ${c.name}: ${err.message}`); }
            const tag = `${id} [${type}] ${c.name}`;
            if (!r || !r.widget) { bad.push(`${tag}: does not compile`); continue; }
            const fr = (v) => HP_WIDGETS.frame(HP_WIDGETS.instance(r.widget), { vals: v, layout: L, t: 1 });
            const a = fr(reading(e, 0)), b = fr(reading(e, 1)), n = fr(none);
            if (a.failed) { bad.push(`${tag}: ${a.failed}`); continue; }
            if (!a.layers.some((l) => l.on)) bad.push(`${tag}: draws nothing`);
            if (look.let && Object.hasOwn(look.let, 'filled') && !barFilled(a)) bad.push(`${tag}: the bar is empty at a reading of 50`);
            if (!reads.test(JSON.stringify(look)) || (look.fits || []).includes('action')) continue;
            withReading++;
            if (a.state === 'nd') bad.push(`${tag}: no data with a reading`);
            else if (drawn(a) === drawn(b)) bad.push(`${tag}: the reading is not drawn`);
            const words = flat(a.layers).filter((l) => l.on && typeof l.text === 'string').map((l) => l.text);
            // A number on a scale is drawn as its scale formats it, so its words are checked by the two readings differing.
            const sc = type === 'number' && window.HP_GAUGES.SCALES[e.slot.of];
            const want = type === 'number' ? '50' : 'SHOWN';
            if (!e.slot.slots && !sc && ['number', 'text', 'state'].includes(type) && words.length && !words.some((t) => t.includes(want))) bad.push(`${tag}: ${want} not drawn (${words.join(' | ')})`);
            // A look that also sends an action (a push, a key) works without a reading.
            if (!look.presses && n.state !== 'nd') bad.push(`${tag}: not no data without a reading`);
          }
        }
        return { entries, files, looks, withReading, bad };
      });
      console.log(`# ${got.entries} generated widgets, ${got.files} widgets with files, ${got.looks} looks checked, ${got.withReading} of them for their reading`);
      // Converting moves a widget from generated to filed, so the floor is on the two together. The
      // gear's own art went to the gear alone and the two-position selector to two-position modes.
      // The floors are the real counts at the 0.4.2 merge of the three conversion parts and Shields.
      assert.ok(got.entries + got.files >= 119 && got.looks >= 351 && got.withReading >= 236, JSON.stringify({ ...got, bad: got.bad.length }));
      assert.deepEqual(got.bad, []);
      await page.close();
    } finally {
      await stop(server);
    }
  });
});

// A review found the fit rules stopped offering the gear's art on transform and the
// two-position selector on modes with more positions. A board saved with one still opens whole.
describe('a saved look its widget no longer offers (Rust service)', () => {
  it('draws the widget in its default look and the load report names it, never a broken or missing tile', skip, async () => {
    const root = join(dir, 'look-gone');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    const w2 = (id, widget, x, y, w, h, look) => ({ id, kind: 'widget', widget, x, y, w, h, look });
    const widgets = [w2('lever', 'transform', 0, 0, 2, 4, 'lever'), w2('key', 'transform', 2, 0, 3, 2, 'gear-key'), w2('sel', 'operator_mode', 5, 0, 4, 2, 'selector')];
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
      dashboards: [{ id: 'generic', name: 'Generic', cell: 48, tabs: [{ id: 'main', name: 'Ship', rows: 6, widgets }] }] }));
    const server = await startServer(root, rec);
    try {
      const page = await open(server, '/dash', { width: 1024, height: 600 });
      await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && fileViews.size === 3, null, { timeout: 15000 });
      const got = await page.evaluate(() => ({
        ids: shown().widgets.map((w) => `${w.id}:${w.look}`),
        drawn: [...fileViews.keys()].sort(),
        broken: document.querySelectorAll('.grid-stack-item .broken, .grid-stack-item .gbroken').length,
        gone: [...lookGone.values()].map((g) => `${g.widget} ${g.look} -> ${g.as}`).sort(),
        report: loadReportHtml(lastWidgets || {}, {}),
      }));
      // The board keeps the saved looks, so a later version that offers them again draws them.
      assert.deepEqual(got.ids, ['lever:lever', 'key:gear-key', 'sel:selector']);
      assert.deepEqual(got.drawn, ['key', 'lever', 'sel']);
      assert.equal(got.broken, 0);
      assert.equal(got.gone.length, 3, JSON.stringify(got.gone));
      assert.ok(got.gone.some((g) => g.startsWith('Operator mode selector -> ')), JSON.stringify(got.gone));
      assert.match(got.report, /3 saved types no longer offered/);
      assert.match(got.report, /type "gear-key"<\/span><span>drawn as /);
      await shot(page, 'look-gone-default-1024x600.png');
      await page.close();
    } finally {
      await stop(server);
    }
  });
});

// The merge walk saw Drake key labels cut ("// FLIGHT", "// ("). Every look that draws a key, at
// its own size, in Drake's wide type: each word fits its key, or at the smallest text it ends in an
// ellipsis with its whole text as the tip; none runs outside its tile.
describe('every key look in the Drake theme (Rust service)', () => {
  it('fits its label and words inside the key, measured in the page', skip, async () => {
    const root = join(dir, 'drake-keys');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    const probe = await startServer(join(dir, 'drake-keys-probe'), rec);
    let specs;
    try {
      const page = await open(probe, '/dash', { width: 1024, height: 600 });
      await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.generated.length > 0);
      specs = await page.evaluate(async () => {
        const out = [];
        for (const id of new Set([...W3.entries.keys(), ...W3.generated.map((g) => g[0])])) {
          const e = await want3(id);
          for (const c of (e && e.looks) || []) {
            // A type draws keys in its own drawing or in the shared drawing it uses.
            const t = typeOf3(c) || {};
            const d = t.drawing && t.drawing.use ? W3.f3.drawings[t.drawing.use] : null;
            if (JSON.stringify([t, d]).includes('"type":"key"')) out.push({ widget: id, look: c.name, w: c.size[0], h: c.size[1] });
          }
        }
        return out;
      });
      await page.close();
    } finally {
      await stop(probe);
    }
    // A tab is 24 x 48 cells, so the looks go on as many tabs as they need.
    const tabs = [];
    let tab = null, x = 0, y = 0, rowH = 0;
    specs.forEach((s, i) => {
      if (x + s.w > 24) { x = 0; y += rowH; rowH = 0; }
      if (!tab || y + s.h > 48) { tab = { id: `t${tabs.length}`, name: `Keys ${tabs.length + 1}`, rows: 48, widgets: [] }; tabs.push(tab); x = 0; y = 0; rowH = 0; }
      tab.widgets.push({ id: `k${i}`, kind: 'widget', widget: s.widget, look: s.look, x, y, w: s.w, h: s.h });
      x += s.w; rowH = Math.max(rowH, s.h);
    });
    for (const t of tabs) t.rows = Math.max(...t.widgets.map((w) => w.y + w.h));
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
      dashboards: [{ id: 'generic', name: 'Generic', theme: 'drake', cell: 48, tabs }] }));
    const name = Object.fromEntries(specs.map((s, i) => [`k${i}`, `${s.widget}:${s.look}`]));
    // With a reading, and without one: a key with no data draws the NO DATA strip under its words.
    const none = join(dir, 'no-reading.jsonl');
    writeFileSync(none, `${Array.from({ length: 600 }, (_, i) => JSON.stringify({ t: i * 100, frame: {} })).join('\n')}\n`);
    for (const replay of [rec, none]) {
      const server = await startServer(root, replay);
      try {
        const page = await open(server, '/dash', { width: 1440, height: Math.max(...tabs.map((t) => t.rows)) * 50 + 120 });
        const got = { texts: 0, bad: [], font: '' };
        for (const t of tabs) {
          await page.click(`#tabs [data-tab="${t.id}"]`);
          await page.waitForFunction((n) => typeof W3 !== 'undefined' && W3 && shown().widgets.length === n && shown().widgets.every((w) => def3(w).def), t.widgets.length, { timeout: 30000 });
          await page.waitForTimeout(800);
          const one = await page.evaluate(() => {
            const bad = [];
            let texts = 0;
            for (const el of document.querySelectorAll('.wff-key .fit')) {
              if (!el.offsetParent) continue;
              texts++;
              const tile = el.closest('.grid-stack-item');
              const r = document.createRange();
              r.selectNodeContents(el);
              const box = r.getBoundingClientRect(), b = tile.getBoundingClientRect();
              const outside = box.left < b.left - 1 || box.right > b.right + 1 || box.top < b.top - 1 || box.bottom > b.bottom + 1;
              const over = el.scrollWidth > el.clientWidth + 1;
              const ellipsed = el.classList.contains('ellip') && el.title === el.textContent.replace(/\u200B/g, '').trim() && parseFloat(getComputedStyle(el).fontSize) <= MIN_TEXT + 0.05;
              // A word never runs into the NO DATA strip of its key.
              const strip = el.closest('.key').querySelector('.kstrip');
              const struck = el.closest('.key').dataset.m === 'nd' && strip && strip.offsetHeight > 0 && box.bottom > strip.getBoundingClientRect().top + 1;
              if ((over || outside || struck) && !ellipsed) bad.push(`${tile.getAttribute('gs-id')} "${el.textContent}"`);
            }
            return { texts, bad, font: getComputedStyle(document.body).fontFamily };
          });
          got.texts += one.texts;
          got.bad.push(...one.bad);
          got.font = one.font;
        }
        console.log(`# ${specs.length} key looks, ${got.texts} key texts in ${got.font}${replay === none ? ', no reading' : ''}`);
        // Most action keys draw their word alone, so there are about as many texts as keys.
        // Without a reading one key draws one text fewer.
        assert.ok(specs.length >= 321 && got.texts >= (replay === none ? 345 : 346), JSON.stringify({ looks: specs.length, texts: got.texts }));
        assert.deepEqual(got.bad.map((b) => `${name[b.split(' ')[0]]} ${b}`), []);
        await page.close();
      } finally {
        await stop(server);
      }
    }
  });

  // The p1 walk saw ESP fill its key and Shields on stay small in one look. One look sizes its word
  // by its key's box and the role's font: at one size every widget's word is one size, and a long
  // one breaks onto two lines before it shrinks.
  it('sizes one look\'s word alike on every widget, a long one on at most two lines, in both themes', skip, async () => {
    const k = (id, widget, look, x, label) => ({ id, kind: 'widget', widget, look, x, y: 0, w: 3, h: 3, ...(label ? { label } : {}) });
    const widgets = [k('a', 'power.shields', 'on-button', 0), k('b', 'esp', 'action-button', 3), k('c', 'decoupled', 'on-button', 6), k('d', 'vtol', 'off-button', 9),
      k('e', 'power.thrusters', 'on-button', 12), k('f', 'gear', 'toggle-button', 15), k('g', 'power.weapons', 'on-button', 18, 'Weapons power full on now')];
    for (const theme of ['rsi', 'drake']) {
      const root = join(dir, `key-words-${theme}`);
      mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
      writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
        dashboards: [{ id: 'generic', name: 'Generic', theme, cell: 48, tabs: [{ id: 'main', name: 'Keys', rows: 3, widgets }] }] }));
      const server = await startServer(root, rec);
      try {
        const page = await open(server, '/dash', { width: 1200, height: 600 });
        await page.waitForFunction((n) => typeof W3 !== 'undefined' && W3 && fileViews.size === n, widgets.length, { timeout: 15000 });
        await page.waitForTimeout(800);
        const got = await page.evaluate(() => [...document.querySelectorAll('.grid-stack-item')].map((t) => {
          const el = t.querySelector('.wff-key .fit.val');
          const fs = parseFloat(getComputedStyle(el).fontSize);
          const r = el.getBoundingClientRect(), b = t.getBoundingClientRect();
          return { id: t.getAttribute('gs-id'), text: el.textContent, fs, lines: Math.round((el.offsetHeight - 0.28 * fs) / (1.05 * fs)),
            inside: r.left >= b.left - 1 && r.right <= b.right + 1 && r.top >= b.top - 1 && r.bottom <= b.bottom + 1 && el.scrollWidth <= el.clientWidth + 1 };
        }));
        const at = Object.fromEntries(got.map((g) => [g.id, g]));
        const why = `${theme} ${JSON.stringify(got)}`;
        // ESP, Shields on, Decouple, VTOL off, Thrusters on and Landing gear: one size. Gear's Deploy
        // key is an On key now, sized with the switch keys below.
        const sizes = ['a', 'b', 'c', 'd', 'e', 'f'].map((id) => at[id].fs);
        assert.ok(Math.max(...sizes) - Math.min(...sizes) < 0.2, why);
        for (const g of got) assert.ok(g.lines <= 2 && g.inside, why);
        // The long label wraps, and is never sized to nothing.
        assert.equal(at.g.lines, 2, why);
        assert.ok(at.g.fs >= MIN_TEXT_PX && at.g.fs >= at.a.fs * 0.6, why);
        await shot(page, `key-words-${theme}-1200x600.png`);
        await page.close();
      } finally {
        await stop(server);
      }
    }
  });

  // The seat round on 0.4.2 saw Door locks, Open/Close Doors, Flight Mode and Guns Mode cut off
  // after a switch to Drake: a file key kept the sizes fitted in RSI's font.
  it('fits a file key\'s words again in the new font when the theme changes', skip, async () => {
    const k = (id, widget, look, x, w, title) => ({ id, kind: 'widget', widget, look, x, y: 0, w, h: 2, ...(title ? { boxes: { title: { text: title } } } : {}) });
    const widgets = [k('a', 'door_locks', 'button', 0, 2), k('b', 'ship.doors', 'action-button', 2, 2, 'Open/Close Doors'),
      k('c', 'operator_mode', 'set-flt-button', 4, 3, 'Flight Mode'), k('d', 'operator_mode', 'set-gun-button', 7, 3, 'Guns Mode')];
    const root = join(dir, 'theme-switch-keys');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
      dashboards: [{ id: 'generic', name: 'Generic', theme: 'rsi', cell: 48, tabs: [{ id: 'main', name: 'Keys', rows: 2, widgets }] }] }));
    const server = await startServer(root, rec);
    try {
      const page = await open(server, '/dash', { width: 1024, height: 600 });
      await page.waitForFunction((n) => typeof W3 !== 'undefined' && W3 && fileViews.size === n, widgets.length, { timeout: 15000 });
      await page.waitForTimeout(800);
      await page.evaluate(() => new Promise((r) => send({ type: 'dash.setTheme', theme: 'drake' }, r)));
      await page.waitForFunction(() => document.body.dataset.theme === 'drake', null, { timeout: 10000 });
      await page.waitForTimeout(1200);
      const cut = await page.evaluate(() => [...document.querySelectorAll('.grid-stack-item .wff-key .fit')].filter((el) => el.offsetParent).filter((el) => {
        const r = el.getBoundingClientRect(), b = el.closest('.key').getBoundingClientRect();
        return el.scrollWidth > el.clientWidth + 1 || r.left < b.left - 1 || r.right > b.right + 1;
      }).map((el) => `${el.textContent} ${el.scrollWidth}/${el.clientWidth}`));
      assert.deepEqual(cut, []);
      await shot(page, 'theme-switch-keys-drake-1024x600.png');
      await page.close();
    } finally {
      await stop(server);
    }
  });

  // The fix round on 0.4.2 saw "Turn on" and "Set lead" fill a switch key on two lines, far larger
  // than the setting's name, and Lock beside Unlock at clearly different sizes. A key word's size is
  // capped by the key's height; a phrase under a label stays on one line at three quarters of that cap or more.
  it('keeps a switch key\'s word modest, on one line, clear of the key edge, and alike beside its pair, in both themes', skip, async () => {
    const pairs = [['flight.gravity_compensation', 'on-key', 'off-key'], ['weapons.gimbals_locked', 'on-key', 'off-key'], ['weapons.use_lag_pips', 'on-key', 'off-key'],
      ['ship.doors', 'on-key', 'off-key'], ['gear', 'deploy-button', 'retract-button'], ['lights', 'on-button', 'off-button'], ['power.shields', 'on-button', 'off-button']];
    const widgets = pairs.flatMap(([widget, a, b], i) => [a, b].map((look, j) => ({ id: `p${i}${j}`, kind: 'widget', widget, look, x: (j + 2 * (i % 3)) * 3, y: Math.floor(i / 3) * 3, w: 3, h: 3 })));
    // The word's box, all its lines, stays under this share of the key's height.
    const MAX_SHARE = 0.3;
    for (const theme of ['rsi', 'drake']) {
      const root = join(dir, `switch-key-words-${theme}`);
      mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
      writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
        dashboards: [{ id: 'generic', name: 'Generic', theme, cell: 48, tabs: [{ id: 'main', name: 'Keys', rows: 9, widgets }] }] }));
      const server = await startServer(root, rec);
      try {
        const page = await open(server, '/dash', { width: 1024, height: 600 });
        await page.waitForFunction((n) => typeof W3 !== 'undefined' && W3 && fileViews.size === n, widgets.length, { timeout: 15000 });
        await page.waitForTimeout(800);
        const got = await page.evaluate(() => [...document.querySelectorAll('.grid-stack-item')].map((t) => {
          const el = t.querySelector('.wff-key .fit.val');
          const k = el.closest('.key').getBoundingClientRect();
          const r = document.createRange();
          r.selectNodeContents(el);
          const w = r.getBoundingClientRect();
          const fs = parseFloat(getComputedStyle(el).fontSize);
          return { id: t.getAttribute('gs-id'), text: el.textContent, fs: Math.round(fs * 10) / 10, lines: Math.round((el.offsetHeight - 0.28 * fs) / (1.05 * fs)),
            share: Math.round((w.height / k.height) * 100) / 100, margin: Math.round(Math.min(w.left - k.left, k.right - w.right, w.top - k.top, k.bottom - w.bottom) * 10) / 10,
            whole: el.scrollWidth <= el.clientWidth + 1 };
        }));
        const at = Object.fromEntries(got.map((g) => [g.id, g]));
        const why = `${theme} ${JSON.stringify(got)}`;
        assert.equal(got.length, widgets.length, why);
        for (const g of got) {
          assert.ok(g.whole && g.margin >= 2, `${g.text} touches its key's edge: ${why}`);
          assert.ok(g.share < MAX_SHARE, `${g.text} fills its key: ${why}`);
        }
        // A word under a label stays on one line; a key word alone still breaks before it shrinks.
        for (const g of got.slice(0, 8)) assert.equal(g.lines, 1, `${g.text} breaks: ${why}`);
        // Each pair reads at one size, or close: Lock and Unlock, Set lag and Set lead.
        for (let i = 0; i < pairs.length; i++) {
          const [a, b] = [at[`p${i}0`], at[`p${i}1`]];
          assert.ok(Math.min(a.fs, b.fs) / Math.max(a.fs, b.fs) >= 0.85, `${a.text} and ${b.text}: ${why}`);
        }
        assert.ok(at.p10.fs === at.p11.fs, `Lock and Unlock: ${why}`);
        await shot(page, `switch-key-words-${theme}-1024x600.png`);
        await page.close();
      } finally {
        await stop(server);
      }
    }
  });
});

// The fix round on 0.4.2 saw "LOC…" and "UNL…" on the Gimbals rocker and the hold ring over
// Doors' OPEN with no reading. Every rocker's words are whole, and no mark covers them.
describe('every rocker look in both themes (Rust service)', () => {
  it('draws each position word whole, clear of the hold ring and the NO DATA strip, with and without a reading', skip, async () => {
    const probe = await startServer(join(dir, 'rockers-probe'), rec);
    let specs;
    try {
      const page = await open(probe, '/dash', { width: 1024, height: 600 });
      await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.generated.length > 0);
      specs = await page.evaluate(async () => {
        const out = [];
        for (const id of new Set([...W3.entries.keys(), ...W3.generated.map((g) => g[0])])) {
          const e = await want3(id);
          for (const c of (e && e.looks) || []) if (/rocker/.test(c.name) || JSON.stringify(typeOf3(c) || {}).includes('"rock-left"')) out.push({ widget: id, look: c.name, w: c.size[0], h: c.size[1] });
        }
        return out;
      });
      await page.close();
    } finally {
      await stop(probe);
    }
    let x = 0, y = 0, rowH = 0;
    const widgets = specs.map((s, i) => {
      if (x + s.w > 24) { x = 0; y += rowH; rowH = 0; }
      const w = { id: `r${i}`, kind: 'widget', widget: s.widget, look: s.look, x, y, w: s.w, h: s.h };
      x += s.w; rowH = Math.max(rowH, s.h);
      return w;
    });
    const rows = Math.max(...widgets.map((w) => w.y + w.h));
    const name = Object.fromEntries(specs.map((s, i) => [`r${i}`, `${s.widget}:${s.look}`]));
    const none = join(dir, 'rockers-no-reading.jsonl');
    writeFileSync(none, `${Array.from({ length: 600 }, (_, i) => JSON.stringify({ t: i * 100, frame: {} })).join('\n')}\n`);
    for (const theme of ['rsi', 'drake']) {
      const root = join(dir, `rockers-${theme}`);
      mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
      writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
        dashboards: [{ id: 'generic', name: 'Generic', theme, cell: 48, tabs: [{ id: 'main', name: 'Rockers', rows, widgets }] }] }));
      for (const replay of [rec, none]) {
        const server = await startServer(root, replay);
        try {
          const page = await open(server, '/dash', { width: 1440, height: rows * 50 + 120 });
          await page.waitForFunction((n) => typeof W3 !== 'undefined' && W3 && fileViews.size === n, widgets.length, { timeout: 30000 });
          await page.waitForTimeout(1500);
          const got = await page.evaluate(() => {
            const bad = [];
            let words = 0, nd = 0;
            const hit = (a, b) => a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
            for (const tile of document.querySelectorAll('.grid-stack-item')) {
              const w = tile.querySelector('.wff');
              const e = entry3(shown().widgets.find((x) => x.id === tile.getAttribute('gs-id')).widget);
              const labels = new Set((e.slot.positions || []).map((p) => String(p.label).toUpperCase()));
              const marks = [...w.querySelectorAll('.wff-hold:not([hidden]), .nd-strip:not([hidden])')].map((m) => m.getBoundingClientRect());
              if (w.dataset.m === 'nd') nd++;
              const b = tile.getBoundingClientRect();
              for (const t of w.querySelectorAll('svg text')) {
                const r = t.getBoundingClientRect();
                if (!r.width || getComputedStyle(t).visibility === 'hidden') continue;
                const text = t.textContent;
                const word = labels.has(text) || labels.has(text.replace(/…$/, ''));
                if (word) words++;
                const cut = text.endsWith('…');
                const outside = r.left < b.left - 1 || r.right > b.right + 1 || r.top < b.top - 1 || r.bottom > b.bottom + 1;
                const covered = word && marks.some((m) => hit(r, m));
                if (cut || outside || covered) bad.push(`${tile.getAttribute('gs-id')} "${text}"${cut ? ' cut' : ''}${outside ? ' outside' : ''}${covered ? ' covered' : ''}`);
              }
            }
            return { bad, words, nd };
          });
          const why = `${theme}${replay === none ? ', no reading' : ''}`;
          console.log(`# ${specs.length} rocker looks, ${got.words} position words, ${got.nd} with no data, ${why}`);
          // Most rockers draw their position words; the window rockers and Port locks draw icons and keys.
          assert.ok(specs.length >= 31 && got.words >= 52, `${why} ${JSON.stringify({ looks: specs.length, words: got.words })}`);
          if (replay === none) assert.ok(got.nd >= 20, `${why}: ${got.nd} with no data`);
          assert.deepEqual(got.bad.map((b) => `${name[b.split(' ')[0]]} ${b}`), [], why);
          await shot(page, `rockers-${theme}${replay === none ? '-no-data' : ''}-1440.png`);
          await page.close();
        } finally {
          await stop(server);
        }
      }
    }
  });
});

describe('the editor bar and the add pane at a small window (Rust service)', () => {
  let s;
  const w2 = (id, widget, x, y, w, h, look) => ({ id, kind: 'widget', widget, x, y, w, h, look });
  const board = { schemaVersion: 5, active: 'generic', switchOnShipChange: false, dashboards: [{ id: 'generic', name: 'Generic', cell: 48, tabs: [{ id: 'main', name: 'Ship', rows: 10, widgets: [
    w2('hr', 'actor.heart_rate', 0, 0, 3, 2, 'readout'), w2('mode', 'master_mode', 3, 0, 4, 2, 'switch'), w2('rock', 'master_mode', 7, 0, 2, 2, 'rocker'),
    w2('gear', 'gear', 0, 2, 2, 4, 'lever'), w2('nav', 'master_mode', 2, 2, 3, 3, 'set-nav-button'), w2('speed', 'ship.speed', 8, 2, 3, 2, 'readout'),
  ] }] }] };
  before(async () => {
    if (!chromium) return;
    const root = join(dir, 'small-editor');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify(board));
    s = await startServer(root, rec);
  });
  after(async () => { await stop(s); });
  const editing = async () => {
    const page = await open(s, '/dash', { width: 1024, height: 600 });
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.entries.size > 0);
    await page.click('[data-do=edit]');
    await page.waitForSelector('#props [data-scope]');
    return page;
  };
  /** A press held for a moment, as a hand presses: the field's change on blur lands while it is down. */
  const slowClick = async (page, sel) => {
    const b = await page.locator(sel).boundingBox();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
    await page.mouse.down();
    await page.waitForTimeout(120);
    await page.mouse.up();
  };

  it('opens the add pane on the first click of Add widget while a text field has the focus', skip, async () => {
    const page = await editing();
    await page.click('.grid-stack-item[gs-id="hr"]');
    // The heart rate readout's Reading, box 2: its size is the player's.
    await page.fill('#props [data-tb-size="2"]', '30');
    assert.ok(await page.evaluate(() => document.activeElement && document.activeElement.matches('[data-tb-size]')));
    await slowClick(page, '[data-do=pane-add]');
    await page.waitForTimeout(200);
    assert.equal(await page.evaluate(() => $('pane').dataset.pane), 'add', 'one click opened the add pane');
    assert.ok(await page.isVisible('#q'));
    // The size was taken on the way: the field's change still ran.
    assert.equal(await page.evaluate(() => work.widgets.find((w) => w.id === 'hr').boxes[2].size), 30);
    await page.fill('#q', 'speed');
    await slowClick(page, '[data-do=pane-dash]');
    await page.waitForTimeout(200);
    assert.equal(await page.evaluate(() => $('pane').dataset.pane), 'dash');
    await page.close();
  });

  it('places a new widget where the board is on screen, never under the pane', skip, async () => {
    const page = await editing();
    await page.click('[data-do=pane-add]');
    for (const q of ['eject', 'heading']) {
      await page.fill('#q', q);
      await page.waitForTimeout(300);
      const before = await page.evaluate(() => work.widgets.length);
      await page.locator('#items .item').first().click();
      await page.waitForFunction((n) => work.widgets.length === n + 1, before);
      await page.waitForTimeout(200);
      const r = await page.evaluate(() => {
        const w = work.widgets[work.widgets.length - 1];
        const t = document.querySelector(`.grid-stack-item[gs-id="${w.id}"]`).getBoundingClientRect();
        const st = $('stage').getBoundingClientRect(), pane = $('pane').getBoundingClientRect();
        return { id: w.id, t: [t.left, t.top, t.right, t.bottom], st: [st.left, st.top, st.right, st.bottom], paneLeft: pane.left };
      });
      assert.ok(r.t[0] >= r.st[0] - 1 && r.t[1] >= r.st[1] - 1 && r.t[2] <= r.st[2] + 1 && r.t[3] <= r.st[3] + 1, JSON.stringify(r));
      assert.ok(r.t[2] <= r.paneLeft + 1, JSON.stringify(r));
      await page.click('#items [data-back]');
    }
    await page.close();
  });

  it('keeps the widget pane\'s buttons in view below its scrolling part', skip, async () => {
    const page = await editing();
    await page.click('.grid-stack-item[gs-id="hr"]');
    for (const id of ['p-dup2', 'p-remove', 'p-deselect']) {
      const r = await page.evaluate((id) => { const b = $(id).getBoundingClientRect(); return { top: b.top, bottom: b.bottom, vh: innerHeight, inFoot: $('pane-foot').contains($(id)) }; }, id);
      assert.ok(r.inFoot && r.top >= 0 && r.bottom <= r.vh, `${id} ${JSON.stringify(r)}`);
    }
    await page.click('#p-deselect');
    await page.waitForFunction(() => $('pane-foot').hidden);
    await page.close();
  });
});

// A review found the shields and power panels and the master mode widget lost their grey,
// since the service greys whole sections by "shields", "power" and "mode" and nothing mapped the
// converted widgets to them. A board saved by 0.4.1 with "Hide when this ship lacks it" on each.
describe('greying on the converted panels and master mode (Rust service, a ship with no shields, power or master mode)', () => {
  it('a panel greys when every slot that can grey is greyed, master mode by its own id, and a saved hide no longer hides', skip, async () => {
    const root = join(dir, 'grey-panels');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    const bare = join(root, 'bare.jsonl');
    const frame = (i) => ({ vehicle: { state: { name: 'Bare', class_name: 'MISC_Bare', manufacturer: 'Made up', health: 1,
      flight: { state: { gear: `${D}DEPLOYED` }, settings: { ifcs_coupled: { enabled: true, active: true } }, instruments: { speed: 10 + (i % 5) } } } } });
    writeFileSync(bare, `${Array.from({ length: 900 }, (_, i) => JSON.stringify({ t: i * 100, frame: frame(i) })).join('\n')}\n`);
    const native = (id, kind, look, x, w, h, hide) => ({ id, kind, look, bind: { kind }, x, y: 0, w, h, ...(hide ? { hideUnsupported: true } : {}) });
    const widgets = [
      native('sh', 'shields', 'outline', 0, 6, 6, true), native('pw', 'power', 'columns', 6, 9, 5, true), native('mm', 'mode', 'selector', 15, 4, 2, true),
      { ...native('mm2', 'mode', 'selector', 19, 4, 2, false), y: 2 },
      { ...native('pw2', 'power', 'columns', 6, 9, 5, false), y: 6 },
    ];
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 4, active: 'generic', switchOnShipChange: false,
      dashboards: [{ id: 'generic', name: 'Generic', tabs: [{ id: 'main', name: 'Ship', rows: 12, widgets }] }] }));
    const server = await startServer(root, bare);
    try {
      const page = await open(server, '/dash', { width: 1440, height: 900 });
      const migrated = await page.evaluate(() => shown().widgets.map((w) => `${w.id}:${w.kind}:${w.widget}:${w.hideUnsupported === true}`));
      assert.deepEqual(migrated, ['sh:widget:panel.shields:true', 'pw:widget:panel.power:true', 'mm:widget:master_mode:true', 'mm2:widget:master_mode:false', 'pw2:widget:panel.power:false']);
      await page.waitForFunction(() => vals.support && vals.support.shields && vals.support.power && vals.support.master_mode, null, { timeout: 30000 });
      await page.waitForTimeout(500);
      const tile = (id) => `.grid-stack-item[gs-id="${id}"]`;
      for (const id of ['sh', 'pw', 'mm']) assert.ok(await page.$(`${tile(id)} .gwrap`), `${id} is greyed, not hidden`);
      assert.equal(await page.getAttribute(`${tile('pw2')} .gwrap`, 'title'), 'Power per system: this ship does not report it');
      assert.match(await page.getAttribute(`${tile('mm2')} .gwrap`, 'title'), /: this ship does not report it$/);
      await shot(page, 'greyed-panels-1440x900.png');
      // The widget pane offers no hide choice.
      await page.click('[data-do=edit]');
      await page.click(tile('sh'));
      await page.waitForSelector('#props h2');
      assert.equal(await page.$('#p-hide'), null);
      await page.close();
    } finally {
      await stop(server);
    }
  });
});

describe('Drake shows what RSI shows, and the add list stops above its buttons (Rust service)', () => {
  let s;
  const w2 = (id, widget, x, y, w, h, look) => ({ id, kind: 'widget', widget, x, y, w, h, look });
  const tabs = [{ id: 'main', name: 'Ship', rows: 6, widgets: [
    w2('air', 'panel.atmosphere', 0, 0, 4, 2, 'air-key'), w2('wpn', 'list.weapons', 5, 0, 4, 4, 'rows'),
  ] }];
  before(async () => {
    if (!chromium) return;
    const root = join(dir, 'drake-content');
    mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
      dashboards: [{ id: 'generic', name: 'Generic', theme: 'drake', cell: 48, tabs }] }));
    // No air, and weapons with names longer than a 4 wide row.
    const file = join(root, 'weapons.jsonl');
    const lines = [];
    for (let i = 0; i < 600; i++) lines.push(JSON.stringify({ t: i * 100, frame: { ...corsair(i), actor: { environment: { breathable_atmosphere: false } }, weapons: { weapons: [{ name: 'CF-337 Panther', is_powered: true, ready_to_fire: true }, { name: 'Ignite II', is_powered: false, ready_to_fire: false }] } } }));
    writeFileSync(file, `${lines.join('\n')}\n`);
    s = await startServer(root, file);
  });
  after(async () => { await stop(s); });

  it('keeps the air key\'s HELMET ON and icon, and every weapon name whole, at their default sizes', skip, async () => {
    const page = await open(s, '/dash', { width: 1024, height: 600 });
    await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && shown().widgets.every((w) => def3(w).def), null, { timeout: 30000 });
    await page.waitForTimeout(1500);
    const got = await page.evaluate(() => {
      const air = document.querySelector('.grid-stack-item[gs-id="air"]');
      const words = [...air.querySelectorAll('.wff-key .fit')].filter((el) => el.offsetParent && !el.classList.contains('gone')).map((el) => el.textContent);
      const icon = Boolean(air.querySelector('.wff-key .key > .ic')) && !air.querySelector('.wff-key .key.icgone');
      const wpn = document.querySelector('.grid-stack-item[gs-id="wpn"]');
      const names = [...wpn.querySelectorAll('svg text')].map((t) => t.textContent);
      return { words, icon, names };
    });
    assert.ok(got.words.includes('NO AIR') && got.words.includes('HELMET ON'), JSON.stringify(got));
    assert.ok(got.icon, `the atmosphere icon stays: ${JSON.stringify(got)}`);
    assert.ok(!got.names.some((n) => n.includes('…')), `no weapon name cut: ${JSON.stringify(got.names)}`);
    assert.ok(got.names.some((n) => n.includes('CF-337')) && got.names.some((n) => n.includes('Panther')), JSON.stringify(got.names));
    await page.close();
  });

  it('ends the add list above Reload files and fades its top edge once scrolled', skip, async () => {
    const page = await open(s, '/dash', { width: 1024, height: 600 });
    await page.click('[data-do=edit]');
    await page.click('[data-do=pane-add]');
    await page.fill('#q', 'power');
    await page.waitForTimeout(300);
    const at = await page.evaluate(() => ({ items: $('items').getBoundingClientRect().bottom, tools: $('wff-tools').getBoundingClientRect().top, rule: getComputedStyle($('wff-tools')).borderTopStyle }));
    assert.ok(at.items <= at.tools && at.rule !== 'none', JSON.stringify(at));
    await page.fill('#q', '');
    await page.evaluate(() => { $('items').scrollTop = 200; $('items').dispatchEvent(new Event('scroll')); });
    await page.waitForTimeout(200);
    assert.ok(await page.evaluate(() => $('items').classList.contains('fade-t')), 'scrolled, the top edge fades');
    await page.evaluate(() => { $('items').scrollTop = 0; $('items').dispatchEvent(new Event('scroll')); });
    await page.waitForTimeout(200);
    assert.ok(!(await page.evaluate(() => $('items').classList.contains('fade-t'))), 'at the top, no fade');
    await page.close();
  });
});

// Fix round 3 on 0.4.2. A tile that reads a crewmate draws their values, so this ship's own
// support never greys or hides it; the widget list cap is the companion's only; gear and
// transform keys say Deploy and Retract.
describe('fix round 3 on 0.4.2 (Rust service)', () => {
  // A ship that sends no shields: after 10 s of fresh frames its shields are learned absent.
  const noShields = (i) => { const f = corsair(i); const s = f.vehicle.state; delete s.shields; s.name = 'Cutter'; s.class_name = 'DRAK_Cutter'; return f; };
  const tile = (page, id) => page.evaluate((id) => {
    const t = document.querySelector(`.grid-stack-item[gs-id="${id}"]`);
    const c = t && t.querySelector('.grid-stack-item-content');
    return c ? { grey: Boolean(c.querySelector('.gwrap')), greyTitle: (c.querySelector('.gwrap') || {}).title || '', hidden: c.classList.contains('ghide') || Boolean(c.querySelector('.ghide')),
      texts: [...c.querySelectorAll('svg text')].map((x) => x.textContent) } : null;
  }, id);

  // "Hide when this ship lacks it" is gone (format 3: inSeat greys, one behaviour); a saved
  // hideUnsupported is dropped, so this ship's own tile greys whether it was saved or not.
  it('a tile reading Rook\'s shields on a ship without shields draws undimmed, with or without a saved hide, and no pane offers hide', skip, async () => {
    const recNo = join(dir, 'no-shields.jsonl');
    writeFileSync(recNo, `${Array.from({ length: 1200 }, (_, i) => JSON.stringify({ t: i * 100, frame: noShields(i) })).join('\n')}\n`);
    for (const theme of ['rsi', 'drake']) {
      const root = join(dir, `reads-no-shields-${theme}`);
      mkdirSync(join(root, 'config/hardpoint/widgets'), { recursive: true });
      writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
        dashboards: [{ id: 'generic', name: 'Generic', theme, cell: 48, tabs: [{ id: 'main', name: 'Reads', rows: 12, widgets: [] }] }] }));
      // A player's panel whose slots both read the shield level: a panel that greys by this ship.
      writeFileSync(join(root, 'config/hardpoint/widgets/shield-pair.json'), JSON.stringify({ format: 3, widgets: { 'shield-pair': {
        name: 'Shield pair', category: 'Mine', tip: 'The shield level twice', theme: 'default',
        data: { hydrogen: 'ship.shields', quantum: 'ship.shields' }, types: { bars: { type: 'fuel-bars' } }, default: 'bars' } } }));
      const relay = await startRelay(['--members', '4']);
      const server = await startServer(root, recNo);
      try {
        const page = await open(server, '/dash', { width: 1024, height: 600 });
        await joinFleet(page, relay.invite);
        const rook = await page.evaluate(() => (fleet.members.find((m) => m.handle === 'Rook' && !m.ship && !m.me) || {}).member);
        assert.ok(rook, 'Rook is on a card');
        await page.waitForFunction(() => vals.support && vals.support['ship.shields'] && vals.support['ship.shields'].state === 'absent', null, { timeout: 30000 });
        const w = (id, widget, look, x, y, ww, hh, more) => ({ id, kind: 'widget', widget, look, x, y, w: ww, h: hh, ...more });
        const board = (hide) => [
          // Clear of the fleet panel at 1024 x 600: 13 cells across.
          w('rs', 'panel.shields', 'readout', 0, 0, 4, 3, { reads: rook, ...(hide ? { hideUnsupported: true } : {}) }),
          w('rb', 'panel.shields', 'bar', 4, 0, 5, 3, { reads: rook, ...(hide ? { hideUnsupported: true } : {}) }),
          w('own', 'panel.shields', 'readout', 9, 0, 4, 3, {}),
          w('pp', 'shield-pair', 'bars', 0, 4, 6, 4, { reads: rook, ...(hide ? { hideUnsupported: true } : {}) }),
          w('ownh', 'panel.shields', 'readout', 6, 4, 4, 3, { hideUnsupported: true }),
        ];
        const save = (widgets) => page.evaluate((widgets) => new Promise((res) => send({ type: 'dash.saveTab', tab: { ...shown(), widgets } }, res)), widgets);
        for (const hide of [true, false]) {
          assert.deepEqual(await save(board(hide)), []);
          await page.waitForFunction((n) => fileViews.size === n && shown().widgets.length === n, 5, { timeout: 15000 });
          const want = await page.waitForFunction(({ rook }) => {
            const m = fleet.members.find((x) => x.member === rook && !x.ship);
            const t = document.querySelector('.grid-stack-item[gs-id="rs"]');
            const text = m && m.values && m.values['ship.shields'] && m.values['ship.shields'].text;
            return text && t && [...t.querySelectorAll('svg text')].some((x) => x.textContent === text || x.textContent.startsWith(text.replace('%', ''))) ? text : null;
          }, { rook }, { timeout: 15000 });
          const why = `hide ${hide}, Rook ${await want.jsonValue()}`;
          for (const id of ['rs', 'rb', 'pp']) {
            const t = await tile(page, id);
            assert.ok(t && !t.grey && !t.hidden, `${id} undimmed: ${why} ${JSON.stringify(t)}`);
          }
          const own = await tile(page, 'own');
          assert.ok(own.grey && own.greyTitle.includes('does not report it'), `this ship's own tile greys: ${JSON.stringify(own)}`);
          const ownh = await tile(page, 'ownh');
          assert.ok(ownh.grey && !ownh.hidden, `a saved hide is dropped: this ship's own tile greys: ${JSON.stringify(ownh)}`);
          if (hide) await shot(page, `reads-rook-shields-on-ship-without-shields-hide-on-${theme}-1024x600.png`);
        }
        // The pane: the crewmate reads picker on every tile here, and no hide option on any.
        await page.click('[data-do=edit]');
        for (const id of ['rs', 'pp', 'own']) {
          await page.click(`.grid-stack-item[gs-id="${id}"]`);
          await page.waitForSelector('#p-reads');
          assert.equal(await page.locator('#p-hide').count(), 0, `no hide option on ${id}`);
        }
        await page.selectOption('#p-reads', rook);
        await page.waitForTimeout(200);
        assert.equal(await page.locator('#p-hide').count(), 0, 'set to read Rook, still no hide option');
        await page.close();
      } finally {
        await stop(server);
        await stop(relay);
      }
    }
  });

  it('offers gear and transform Deploy and Retract keys, and no Turn on or Turn off beside them, in both themes', skip, async () => {
    const k = (id, widget, look, x) => ({ id, kind: 'widget', widget, look, x, y: 0, w: 3, h: 3 });
    const widgets = [k('gd', 'gear', 'deploy-button', 0), k('gr', 'gear', 'retract-button', 3), k('td', 'transform', 'deploy-button', 7), k('tr', 'transform', 'retract-button', 10)];
    for (const theme of ['rsi', 'drake']) {
      const root = join(dir, `deploy-keys-${theme}`);
      mkdirSync(join(root, 'config/hardpoint'), { recursive: true });
      writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
        dashboards: [{ id: 'generic', name: 'Generic', theme, cell: 48, tabs: [{ id: 'main', name: 'Keys', rows: 6, widgets }] }] }));
      const server = await startServer(root, rec);
      try {
        const page = await open(server, '/dash', { width: 1024, height: 600 });
        await page.waitForFunction((n) => typeof W3 !== 'undefined' && W3 && fileViews.size === n, widgets.length, { timeout: 15000 });
        await page.waitForTimeout(800);
        const got = await page.evaluate(() => Object.fromEntries([...document.querySelectorAll('.grid-stack-item')].map((t) => [t.getAttribute('gs-id'), t.textContent.replace(/\s+/g, ' ').trim()])));
        const why = `${theme} ${JSON.stringify(got)}`;
        for (const id of ['gd', 'td']) assert.match(got[id], /Deploy/, why);
        for (const id of ['gr', 'tr']) assert.match(got[id], /Retract/, why);
        for (const text of Object.values(got)) assert.doesNotMatch(text, /Turn (on|off)/, why);
        // Each choice as name:type:phrase, the phrase the widget's choice gives the drawing.
        const looks = await page.evaluate(() => ['gear', 'transform'].map((id) => entry3(id).looks.map((l) => `${l.name}:${l.f3.type}:${(l.f3.options || {}).phrase || ''}`)));
        for (const names of looks) {
          assert.ok(!names.some((n) => n.startsWith('on-key:') || n.startsWith('off-key:')), JSON.stringify(names));
          assert.ok(names.includes('deploy-button:on-key:Deploy') && names.includes('retract-button:off-key:Retract'), JSON.stringify(names));
        }
        await shot(page, `gear-transform-deploy-retract-keys-${theme}-1024x600.png`);
        await page.close();
      } finally {
        await stop(server);
      }
    }
  });

  // Format 3 widget files are small (the drawing is the type's): 40 of one widget each all load
  // and are all sent. With `perFile` widgets in each, the list passes the companion's 1 MiB cap.
  const bigFolder = (root, theme, perFile = 1) => {
    mkdirSync(join(root, 'config/hardpoint/widgets'), { recursive: true });
    const text = (i) => ({ id: i + 1, name: `Line ${i + 1}`, role: 'label', font: 'theme', placement_center: [48, 8 + 6 * i], size: 8, default_text: 'x'.repeat(30) });
    writeFileSync(join(root, 'config/hardpoint/types.json'), JSON.stringify({ format: 3, types: {
      big: { kind: 'basic', name: 'Big', fits: ['number'], size: [2, 2], drawing: { layers: [] }, textBoxes: Array.from({ length: 12 }, (_, i) => text(i)) } } }));
    for (let i = 0; i < 40; i++) {
      const id = `big-${String(i).padStart(2, '0')}`;
      const one = (n) => ({ name: `Big ${i} ${n}`, category: 'Mine', tip: 'A big player widget', theme: 'default', data: 'ship.speed', types: { big: {} }, default: 'big' });
      const widgets = { [id]: one(0) };
      for (let n = 1; n < perFile; n++) widgets[`${id}-${n}`] = one(n);
      writeFileSync(join(root, `config/hardpoint/widgets/${id}.json`), JSON.stringify({ format: 3, widgets }));
    }
    writeFileSync(join(root, 'config/hardpoint/dashboards.json'), JSON.stringify({ schemaVersion: 5, active: 'generic', switchOnShipChange: false,
      dashboards: [{ id: 'generic', name: 'Generic', theme, cell: 48, tabs: [{ id: 'main', name: 'Mine', rows: 6, widgets: [{ id: 'b39', kind: 'widget', widget: 'big-39', look: 'big', x: 0, y: 0, w: 2, h: 2 }] }] }] }));
  };
  it('loads every player file on this PC, in both themes', skip, async () => {
    for (const theme of ['rsi', 'drake']) {
      const root = join(dir, `all-load-${theme}`);
      bigFolder(root, theme);
      const server = await startServer(root, rec);
      try {
        const page = await open(server, '/dash', { width: 1024, height: 600 });
        await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && W3.entries.size > 0, null, { timeout: 15000 });
        const got = await page.evaluate(() => ({ big: [...W3.entries.keys()].filter((id) => id.startsWith('big-')).length,
          refused: (W3.f3.report || []).filter((f) => f.level === 'refused').map((f) => `${f.file}: ${f.reason}`) }));
        assert.equal(got.big, 40, `this PC loads every valid file: ${JSON.stringify(got)}`);
        assert.deepEqual(got.refused, [], 'none refused here');
        await page.waitForFunction(() => fileViews.has('b39'), null, { timeout: 15000 });
        assert.ok(!(await tile(page, 'b39')).grey, 'the last file works on this PC');
        await page.close();
      } finally {
        await stop(server);
      }
    }
  });

  it('names a file past the companion cap in the load report, in both themes', skip, async () => {
    for (const theme of ['rsi', 'drake']) {
      const root = join(dir, `not-sent-${theme}`);
      bigFolder(root, theme, 25);
      const server = await startServer(root, rec);
      try {
        const page = await open(server, '/dash', { width: 1024, height: 600 });
        await page.waitForFunction(() => typeof W3 !== 'undefined' && W3 && lastWidgets && Array.isArray(lastWidgets.notSent), null, { timeout: 15000 });
        const got = await page.evaluate(() => ({ notSent: lastWidgets.notSent.map((e) => e.file) }));
        assert.ok(got.notSent.length > 0 && got.notSent.includes('widgets/big-39.json'), JSON.stringify(got));
        await page.click('[data-do=edit]');
        await page.click('[data-do=pane-add]');
        await page.click('#wff-report');
        await page.waitForSelector('#load-report:not([hidden])');
        const report = await page.textContent('#load-report');
        assert.match(report, new RegExp(`Not sent to a companion \\(${got.notSent.length}\\)`));
        assert.match(report, /works on this PC but is not sent to the companion/);
        assert.match(report, /widgets\/big-39\.json/);
        await shot(page, `load-report-not-sent-to-companion-${theme}-1024x600.png`);
        await page.close();
      } finally {
        await stop(server);
      }
    }
  });
});

// Hold is a key on the action only: the door-lock latch holds to unlock
// (v_unlock_all_doors) and not to lock. inSeat is too: out of a ship's seat, a ship's tile greys
// and an emote's does not.
describe('a hold per state and a seat per action (Rust service)', () => {
  const frames = (file, frame) => writeFileSync(file, `${Array.from({ length: 900 }, (_, i) => JSON.stringify({ t: i * 100, frame })).join('\n')}\n`);
  const doors = (lock) => ({ actor: { vitals: { heart_rate: 72 } }, vehicle: { state: { name: 'Corsair', class_name: 'DRAK_Corsair', doors: { lock_state: `DOOR_LOCK_STATE_${lock}` } } } });
  /**
   * Places door_locks as the latch whose states hold by the state entered (unlocking holds,
   * locking does not), with an ATC and a wave. Answers the latch's control name.
   */
  async function board(page) {
    return page.evaluate(async () => {
      const e = await want3('door_locks');
      const perState = (ct) => ct.latch && ct.states.some((st) => st.can && st.hold) && ct.states.some((st) => st.can && !st.hold);
      const c = e.looks.find((l) => (l.f3.controls || []).some(perState));
      const area = c.f3.controls.find(perState).name;
      const widgets = [
        { id: 'locks', kind: 'widget', widget: 'door_locks', look: c.name, x: 0, y: 0, w: c.size[0], h: c.size[1] },
        { id: 'atc', kind: 'widget', widget: 'v_atc_request', x: 6, y: 0, w: 3, h: 3 },
        { id: 'wave', kind: 'widget', widget: 'emote_wave', x: 10, y: 0, w: 3, h: 3 },
        { id: 'gimbals', kind: 'widget', widget: 'weapons.gimbals_locked', look: 'push', x: 0, y: 5, w: 2, h: 2 },
        { id: 'gimbals-read', kind: 'widget', widget: 'weapons.gimbals_locked', look: 'readout', x: 3, y: 5, w: 3, h: 2 },
      ];
      await new Promise((r) => send({ type: 'dash.saveTab', tab: { id: 'main', name: 'Ship', rows: 8, widgets } }, r));
      return area;
    });
  }
  // The latch's press area as the last frame names it: the one on the latch's control.
  const pressOn = (page, control) => page.evaluate((c) => ((fileViews.get('locks').last.press || []).find((p) => p.control === c) || {}).id, control);
  const at = (page, id, area) => page.evaluate(([i, a]) => holds3(shown().widgets.find((w) => w.id === i), a), [id, area]);
  const rings = (page) => page.$$eval('.grid-stack-item[gs-id="locks"] .wff-hold, .grid-stack-item[gs-id="locks"] .hold-ring', (r) => r.filter((x) => !x.hidden && x.offsetParent && !x.closest('[hidden]')).length);

  it('the door-lock latch rings only to unlock, and a seat tile greys on foot while an emote does not', skip, async () => {
    for (const [lock, holds] of [['LOCKED', true], ['UNLOCKED', false]]) {
      const root = join(dir, `latch-${lock}`);
      const replay = join(root, 'doors.jsonl');
      mkdirSync(root, { recursive: true });
      frames(replay, doors(lock));
      const server = await startServer(root, replay);
      try {
        const page = await open(server, '/dash', { width: 1440, height: 900 });
        await page.waitForFunction(() => typeof W3 !== 'undefined' && W3);
        const control = await board(page);
        await page.waitForFunction(() => fileViews.size >= 3 && fileViews.get('locks') && fileViews.get('locks').last && (fileViews.get('locks').last.press || []).length > 0, null, { timeout: 30000 });
        const area = await pressOn(page, control);
        assert.ok(area, 'the latch has a press area');
        await page.waitForFunction(([a, h]) => holds3(shown().widgets.find((w) => w.id === 'locks'), a) === h, [area, holds], { timeout: 15000 });
        assert.equal(await at(page, 'locks', area), holds, lock);
        await page.waitForTimeout(500);
        assert.equal((await rings(page)) > 0, holds, `${lock}: the ring shows only while the press would unlock`);
        assert.equal(await page.evaluate(() => seatOff(shown().widgets.find((w) => w.id === 'atc'))), false, 'seated: the ATC works');
        await page.close();
      } finally {
        await stop(server);
      }
    }
    const root = join(dir, 'on-foot');
    const replay = join(root, 'foot.jsonl');
    mkdirSync(root, { recursive: true });
    frames(replay, { actor: { vitals: { heart_rate: 72 } }, weapons: { settings: { gimbals_locked: true } } });
    const server = await startServer(root, replay);
    try {
      const page = await open(server, '/dash', { width: 1440, height: 900 });
      await page.waitForFunction(() => typeof W3 !== 'undefined' && W3);
      await board(page);
      await page.waitForFunction(() => fileViews.size >= 3 && vals.outOfSeat === true, null, { timeout: 30000 });
      await page.waitForTimeout(500);
      const off = await page.evaluate(() => Object.fromEntries(['locks', 'atc', 'wave'].map((id) => [id, seatOff(shown().widgets.find((w) => w.id === id))])));
      assert.deepEqual(off, { locks: true, atc: true, wave: false });
      assert.match(await page.getAttribute('.grid-stack-item[gs-id="atc"] .gwrap', 'title'), /only in a ship's seat$/);
      // A switch whose presses need the seat greys with the reason; a readout of the same data,
      // which is not the seat's, shows its reading.
      const gimbals = await page.evaluate(() => Object.fromEntries(['gimbals', 'gimbals-read'].map((id) => [id, seatOff(shown().widgets.find((w) => w.id === id))])));
      assert.deepEqual(gimbals, { gimbals: true, 'gimbals-read': false });
      assert.match(await page.getAttribute('.grid-stack-item[gs-id="gimbals"] .gwrap', 'title'), /only in a ship's seat$/);
      // The readout says the position in the switch's own words.
      const drawn = (id) => page.evaluate((i) => (((fileViews.get(i) || {}).last || {}).layers || []).map((l) => l.text).filter(Boolean).join(' '), id);
      await page.waitForFunction(() => (((fileViews.get('gimbals-read') || {}).last || {}).layers || []).some((l) => l.text === 'LOCKED'), null, { timeout: 15000 });
      assert.doesNotMatch(await drawn('gimbals'), /\b(ON|OFF|LOCKED|UNLOCKED)\b/);
      assert.equal(await page.$('.grid-stack-item[gs-id="wave"] .gwrap'), null);
      await page.close();
    } finally {
      await stop(server);
    }
  });

  // The Toggle key flips from the game's reading: to unlock it holds for v_unlock_all_doors, the
  // action the service will send, and to lock it is a plain press.
  it('the door-lock Toggle key holds only when its flip would unlock', skip, async () => {
    for (const [lock, holds] of [['LOCKED', true], ['UNLOCKED', false]]) {
      const root = join(dir, `toggle-key-${lock}`);
      const replay = join(root, 'doors.jsonl');
      mkdirSync(root, { recursive: true });
      frames(replay, doors(lock));
      const server = await startServer(root, replay);
      try {
        const page = await open(server, '/dash', { width: 1440, height: 900 });
        await page.waitForFunction(() => typeof W3 !== 'undefined' && W3);
        await page.evaluate(async () => {
          const widgets = [{ id: 'tk', kind: 'widget', widget: 'door_locks', look: 'action-button', x: 0, y: 0, w: 3, h: 3 }];
          await new Promise((r) => send({ type: 'dash.saveTab', tab: { id: 'main', name: 'Ship', rows: 8, widgets } }, r));
        });
        await page.waitForFunction(() => fileViews.get('tk') && fileViews.get('tk').last && (fileViews.get('tk').last.press || []).length > 0, null, { timeout: 30000 });
        const area = await page.evaluate(() => fileViews.get('tk').last.press[0].id);
        await page.waitForFunction(([a, h]) => holds3(shown().widgets.find((w) => w.id === 'tk'), a) === h, [area, holds], { timeout: 15000 });
        await page.evaluate(() => { window.sentLog = []; const real = send; send = (m, cb) => { window.sentLog.push(m); return real(m, cb); }; });
        const box = await page.$eval('.grid-stack-item[gs-id="tk"] .grid-stack-item-content', (el) => { const r = el.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; });
        await page.mouse.move(box.x, box.y);
        await page.mouse.down();
        await page.waitForTimeout(1900);
        await page.mouse.up();
        await page.waitForTimeout(300);
        const sent = await page.evaluate(() => window.sentLog.filter((m) => m.type === 'hold.start' || m.type === 'widget.press'));
        const started = sent.filter((m) => m.type === 'hold.start').map((m) => m.action);
        const press = sent.find((m) => m.type === 'widget.press');
        assert.deepEqual(started, holds ? ['v_unlock_all_doors'] : [], `${lock}: the hold is for the action the flip sends`);
        assert.ok(press, `${lock}: the press is sent`);
        assert.equal(Boolean(press.confirmed), holds, `${lock}: the press is confirmed only after a hold`);
        await page.close();
      } finally {
        await stop(server);
      }
    }
  });
});

describe('debug logging writes each kind of read to the file (Rust service, synthetic Corsair)', () => {
  it('a reported number, switch, mode and list log their reading; unreported ones log nothing', skip, async () => {
    const server = await startServer(join(dir, 'debug-reads'), rec);
    const file = join(server.settings, 'hardpoint-debug.log');
    try {
      const page = await open(server, '/dash', { width: 1440, height: 900 });
      await page.waitForFunction(() => typeof W3 !== 'undefined' && W3);
      await page.evaluate(async () => {
        const widgets = [
          { id: 'speed', kind: 'widget', widget: 'ship.speed', look: 'readout', x: 0, y: 0, w: 4, h: 2 },
          { id: 'g', kind: 'widget', widget: 'actor.heart_rate', look: 'readout', x: 4, y: 0, w: 4, h: 2 },
          { id: 'lights', kind: 'widget', widget: 'lights', look: 'rocker', x: 8, y: 0, w: 4, h: 2 },
          { id: 'vtol', kind: 'widget', widget: 'vtol', look: 'rocker', x: 12, y: 0, w: 4, h: 2 },
          { id: 'mm', kind: 'widget', widget: 'master_mode', look: 'rocker', x: 16, y: 0, w: 4, h: 2 },
          { id: 'op', kind: 'widget', widget: 'operator_mode', look: 'rocker', x: 20, y: 0, w: 4, h: 2 },
          { id: 'shields', kind: 'widget', widget: 'panel.shields', look: 'combat', x: 0, y: 3, w: 6, h: 6 },
        ];
        await new Promise((r) => send({ type: 'dash.saveTab', tab: { id: 'main', name: 'Ship', rows: 10, widgets } }, r));
      });
      await page.waitForFunction(() => fileViews.size >= 7, null, { timeout: 15000 });
      await wait(1000);
      assert.equal(existsSync(file) ? readFileSync(file, 'utf8') : '', '', 'nothing is written while the setting is off');
      // What the Settings checkbox does when a player turns it on.
      await page.evaluate(() => { debug.on = true; readsLogged.clear(); send({ type: 'debug.set', on: true }); drawAll(); });
      const ids = ['ship.speed', 'actor.heart_rate', 'lights', 'vtol', 'master_mode', 'operator_mode', 'shields.faces', 'countermeasures'];
      const reads = () => {
        const got = {};
        for (const l of (existsSync(file) ? readFileSync(file, 'utf8') : '').split('\n')) {
          const m = l.match(/ read \[[^\]]*\] (?:.* \()?([a-z_.]+)\)? = (.*)$/);
          if (m) got[m[1]] = m[2];
        }
        return got;
      };
      let got = {};
      for (let i = 0; i < 40 && !ids.every((id) => id in got); i++) {
        await wait(250);
        got = reads();
      }
      assert.match(got['ship.speed'], /^"\d+/, 'a number logs its reading');
      assert.equal(got.lights, '"ON"', 'a switch logs its state from vals.toggles');
      assert.equal(got.master_mode, '"scm"', 'a mode logs its position from vals.modes');
      assert.match(got['shields.faces'], /^\[\{"value":0\.9/, 'a list logs its rows from vals.lists');
      assert.deepEqual([got['actor.heart_rate'], got.vtol, got.operator_mode, got.countermeasures], ['nothing', 'nothing', 'nothing', 'nothing'], JSON.stringify(got));
      assert.match(readFileSync(file, 'utf8'), / read \[lights, type rocker\] vehicle\.state\.[a-z_.]+ \(lights\) = "ON"/);
      // Nothing is left of the Debug panel: no element, no script, no words for it.
      assert.equal(await page.$('#debug-panel'), null);
      assert.equal(await page.evaluate(() => typeof HP_DEBUG), 'undefined');
      assert.equal((await fetch(`${server.url}/debug-log.js`)).status, 404);
      assert.doesNotMatch(readFileSync(join(ROOT, 'pages/dash.html'), 'utf8'), /Debug panel|debug-panel|the widget's JSON/);
      await page.close();
    } finally {
      await stop(server);
    }
  });
});
