# Hauling test fixtures

Text from the LIVE 5.0.0 hauling test (19 Dec 2026): one Ling Hauling contract accepted at PSS
Alpha, loaded at Levski and Port Tressler, delivered at NB Int. Spaceport, and one Tungsten offer
from Port Tressler. No player names and no coordinates.

- `ling-contract-page.txt`: the contract page's objectives and the largest-box line, as the
  screen reader returned them, with its slips ("O" bullets, "O/12 scu", a wrapped line).
- `tungsten-offer.txt`: the offer's three drops, with "0/5" read as "O/S".

The telemetry objective lines, the log's objective lines and the location ids are in
`tests/hauling_test.rs`.
