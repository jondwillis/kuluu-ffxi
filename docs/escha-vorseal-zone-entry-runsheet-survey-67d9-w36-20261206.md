# Runsheet: Escha Ru'Aun Vorseal activation on zone entry and free reactivation

Bead: kuluu-next-f6s0.27.17.6 (fixture), paired run under kuluu-next-f6s0.27.17.2.
Residual gap: "content: Escha Ru’Aun Vorseal activation on zone entry and free reactivation after expiry".
Fixture: `dremi-talk-9700-9704`. The hook is the mounted zone script `fixtures/dremi-talk-9700-9704/Zone.lua` (mount `/server/scripts/zones/Escha_RuAun/Zone.lua`), documented in its header and in `Dremi.lua`. The engine binds zone callbacks at zone load, so a runtime wrap of `Zone.onZoneIn` is never called (survey-67d9-p93). Synthetic provider, not LSB behaviour.
Expected text follows the Square Enix August 2015 update (activation on entry, free reactivation after expiry) and the p87 lines.

## Before you start

1. Acquire the leases and the local slot as in the bead-cycle environment reference. Stop on "held by".
2. Run `python3 scripts/hub_push.py --sync`. Before step 3, read `print(tostring(xi.zones.Escha_RuAun.Zone.vorsealWrapped))` through `!exec` in the map log: it must print true right after login, with no Talk needed (the zone overlay sets it). Check that both overlays mount (Dremi.lua and Zone.lua): `python3 scripts/synthetic_provider.py place <char> dremi-talk-9700-9704` (character offline).
3. Pick two local characters, one for the reference and one for Kuluu. Log in with `python3 scripts/synthetic_provider.py local <slot> creds`.
4. Stage by `UPDATE chars` through `synthetic_provider.py sql` (zone 289 at -10,-34,-457; a second stage in another zone, such as 288 Escha - Zi'Tah). Never use `!pos`.
5. Start the reference with the XI_CONTROL_PORT step: set `XI_CONTROL_PORT` to a free port, launch the pinned baseline, read the port from the launch record. Launch Kuluu with `--menu-profile baseline --chat-keep-visible`.

## Steps (run both clients)

1. Stage both characters in zone 288. `!exec player:setLocalVar('vsScen',7)`, `vsReset 1`.
2. Stage in 289 next to Dremi. Talk, Receive vorseals, buy 2 seals of HP+/MP+. This sets the char variable vsBought 1 (setCharVar, kept across zoning). Set `vsScen` again after each zone change: it is a local variable and clears. Expect the p87 purchase lines, no status icon yet.
3. Stage to 288 by `UPDATE chars`, log in again, then stage to 289 and log in. Wait about 5 s after the zone-in.
   Expect "The vorseal begins to glow softly." (7835) and the status 602 icon.
4. Remove the status with `vsStatus 3` and Talk. Expect "The power of your vorseal wanes...", then the wears-off line, icon cleared.
   The overlay now prints the wanes line before it removes the status, as the reference does.
5. Leave and re-enter 289 as in step 3 without buying anything. Expect the glow line and icon again (vsBought stays set), silt unchanged (free reactivation).
6. Control: `!exec player:setCharVar('vsReact', 2)`, repeat step 5. Expect no glow line and no icon.
7. Control: new character with no purchase and char variable `vsReact` 0. Expect nothing on entry.

## Record

- Compare per client: glow line text and position in the chat log, icon, delay after zone-in, wears-off order after step 4.
- Write the pair under `docs/escha-provider-paired-observations-<worker>-<date>.json` as the p87 file does.
- If no glow line arrives, check that `vorsealWrapped` prints true (the Zone.lua overlay is mounted) and that the map log has no Lua error from Zone.lua. If the overlay is mounted and no line arrives, record a missing zone-in hook on the Bead.
- Restore: reset the fixture characters, release the server, leases and reservation.
