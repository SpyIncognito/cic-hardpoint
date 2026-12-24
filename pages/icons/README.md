# pages/icons

Hardpoint's own icon set for the dashboard widget looks. `dash.html` loads the ones it uses from
`/icons/<name>.svg` and draws them inline in 24 or 48 px boxes; the set is also reviewed in the widget
library (kept outside this repo).

Style: a 24 x 24 viewBox, 2 px stroke, round caps and joins, no fill except small solid dots,
one colour through `currentColor` so the theme colours them. A base can restyle the strokes in
CSS (Drake squares the caps and joins). All original art.

Status: **ready** the field is sent today; **hidden until verified** in schema but not confirmed
sent, or kept off the palette; **waiting on data** not in schema.

| Icon | Purpose | Field | Status |
|---|---|---|---|
| `health` | Health | `actor.health (vitals.health)` | ready |
| `oxygen` | Oxygen | `actor.oxygen (vitals.oxygen)` | ready |
| `hydration` | Hydration (thirst) | `actor.thirst (vitals.thirst)` | ready |
| `nutrition` | Nutrition (hunger) | `actor.hunger (vitals.hunger)` | ready |
| `body-temp` | Body temperature | `actor.body_temperature (vitals.body_temperature)` | ready |
| `pressure` | Ambient pressure on the body | `actor.pressure (vitals.pressure)` | ready |
| `g-force` | G load | `ship.g_force, ship.g_force_max (flight.instruments.g_meter)` | ready |
| `heading` | Heading | `ship.heading (flight.instruments.heading)` | ready |
| `altitude` | Altitude | `ship.altitude (flight.instruments.altitude)` | ready |
| `vertical-speed` | Vertical speed | `ship.vertical_speed (flight.instruments.vertical_speed_indicator)` | ready |
| `shields` | Shields | `vehicle.state.shields.level, .faces[]` | ready |
| `gear` | Landing gear | `ship.gear (flight.state.gear)` | ready |
| `gear-down` | Landing gear down: the wheel straight down from its mount | `ship.gear` (flight.state.gear DEPLOYED) | ready |
| `gear-moving` | Landing gear moving: the wheel swung 45 degrees | `ship.gear` (DEPLOYING or RETRACTING) | ready |
| `gear-up` | Landing gear up: the wheel swung fully back beside its mount | `ship.gear` (RETRACTED) | ready |
| `lights` | Ship lights | `vehicle.state.lights_enabled` | ready |
| `mode-nav` | Master mode NAV | `ship.master_mode (master_mode.mode)` | ready |
| `mode-scm` | Master mode SCM | `ship.master_mode (master_mode.mode)` | ready |
| `caution` | Caution, any annunciator lit | `vehicle.state.annunciators.*` | hidden until verified |
| `coupled` | Flight assist: coupled | `flight.settings.ifcs_coupled` | hidden until verified |
| `esp` | Flight assist: ESP (stick precision) | `flight.settings.ifcs_esp` | hidden until verified |
| `g-safe` | Flight assist: G-safe | `flight.settings.ifcs_g_safe` | hidden until verified |
| `cruise` | Flight assist: cruise mode | `flight.settings.ifcs_cruise_mode` | hidden until verified |
| `speed-limiter` | Flight assist: speed limiter | `flight.settings.ifcs_speed_limiter` | hidden until verified |
| `proximity` | Flight assist: proximity assist | `flight.settings.ifcs_proximity_assist, ifcs_proximity_assist_landing` | hidden until verified |
| `gravity-comp` | Flight assist: gravity compensation | `flight.settings.ifcs_gravity_compensation` | hidden until verified |
| `wind-comp` | Flight assist: wind compensation | `flight.settings.ifcs_wind_compensation` | hidden until verified |
| `hud-advanced` | Advanced HUD (SCM, NAV) | `flight.settings.advanced_hud_enabled_scm, _nav` | hidden until verified |
| `hud-labels` | HUD labels | `flight.settings.advanced_hud_labels` | hidden until verified |
| `course-prediction` | Course prediction line | `flight.settings.course_prediction` | hidden until verified |
| `light-amp` | Light amplification | `flight.settings.flight_light_amplification` | hidden until verified |
| `gimbal-lock` | Weapons: gimbals locked | `weapons.settings.gimbals_locked` | hidden until verified |
| `staggered-fire` | Weapons: staggered fire | `weapons.settings.staggered_fire` | hidden until verified |
| `precision-lines` | Weapons: precision lines | `weapons.settings.precision_lines` | hidden until verified |
| `lag-pips` | Weapons: lag pips | `weapons.settings.use_lag_pips` | hidden until verified |
| `decoy` | Countermeasures: decoys left | `weapons.countermeasures[]` (type DECOY, amount) | ready |
| `noise` | Countermeasures: noise left | `weapons.countermeasures[]` (type NOISE, amount) | ready |
| `missile` | Missiles remaining, per salvo, selected type | not in schema | waiting on data |
| `heart-rate` | Heart rate | `actor.heart_rate (vitals.heart_rate)` | ready |
| `radiation` | Ambient radiation | `actor.environment.ambient_radiation_rate (no core value)` | hidden until verified |
| `boost` | Boost | `flight.instruments.boost (engaged, critical need core values)` | waiting on data |
| `force-feedback` | Force feedback | `force_feedback.* (no core values)` | hidden until verified |
| `power` | Power | `vehicle.state.power.* (bools; pips and output not in schema)` | ready |
| `quantum` | Quantum drive and nav target | `quantum_fuel in schema; target not in schema` | waiting on data |
| `door` | Doors | `vehicle.state.doors (open_state, lock_state)` | ready |
| `atmosphere` | Breathable atmosphere | `actor.environment.breathable_atmosphere` | hidden until verified |
| `gravity` | Local gravity | `actor.gravity (vitals.gravity)` | hidden until verified |
| `injury` | Per-limb injury | `not in schema` | waiting on data |
| `contract` | Contract card | `not in schema` | waiting on data |
| `zone` | Zone or jurisdiction | `not in schema` | waiting on data |
| `journal` | Event journal | `events.events[].type (six types only); text not in schema` | waiting on data |
| `cooler` | Caution lamp: coolers (COOL) | `vehicle.state.annunciators.cool (caution.cool)` | ready |
| `radar` | Caution lamp: radar (RADR) | `vehicle.state.annunciators.radr (caution.radr)` | ready |
| `atc` | ATC request: a control tower calling out | action `v_atc_request` (the game does not report the answer) | ready |
| `atc-loading` | Loading area request: a crate coming down to a pad | action `v_atc_loading_area_request` | ready |
| `docking` | Docking request: a docking collar with an arrow in | action `v_toggle_docking_request` | ready |
| `lock` | Lock all ports | action `v_lock_all_ports` (no lock state reported) | ready |
| `unlock` | Unlock all ports | action `v_unlock_all_ports` (no lock state reported) | ready |
