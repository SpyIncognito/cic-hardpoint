// The format 1 files 0.4.2 turned into format 2 looks stay as test fixtures: the engine still reads format 1.
const path = require("node:path");

const F1_DIR = path.join(__dirname, "../fixtures/widgets-f1");
const PAGES_DIR = path.join(__dirname, "../../pages/widgets");
const MOVED = new Set(["pulse", "pulse-sweep", "nav-scm-rocker", "nav-scm-rocker-3", "gear-key", "gear-tile", "push-round", "push-square", "push-square-atc", "push-wide", "body-figure", "body-xray", "body-temp-column", "dial-outside-temp", "state-gravity", "state-atmosphere", "zone-chips", "session"]);
const widgetFile = (name) => path.join(MOVED.has(name) ? F1_DIR : PAGES_DIR, `${name}.json`);

module.exports = { widgetFile, F1_DIR, PAGES_DIR };
