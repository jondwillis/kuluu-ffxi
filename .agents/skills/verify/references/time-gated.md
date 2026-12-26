# Time-gated content

Do not wait in real time for game time or a timetable.
Move the server clock on a leased local server, or seed the state.

## Rules

- `!addtime` and `!exec SetTimeOffset(N)` move the clock of every client on that server.
- Send them only to a leased LOCAL server: `python3 scripts/synthetic_provider.py local any lock acquire --why time`.
- Never send them to `xi-trial`. Other players share its clock, ships, races, and weather.
- `!setweather` changes the whole current zone. Treat it like a clock change.
- Character-local routes are safe on a shared server for your own leased character: `!pos`, `!additem`, `!addkeyitem`, `!exec player:setCharVar(...)`.
- `!addtime` needs `gmlevel` 5. `!setweather` and `!time` need `gmlevel` 1.
- `!addtime N` is absolute from the real clock. A new call replaces the old offset.
- With clients logged in, set the clock only with `python3 scripts/vana_step.py`. It never moves backward.
  To return to the real clock, log both clients out, then release the server.
- `lock release` stops the stack. That clears the offset, because it is process state.
- The Vana'diel clock runs 25 times faster than the earth clock. A day is 57.6 min and an hour is 144 s.
- The clock keeps running after you send the line. Land 5 Vana'diel minutes early and act within 10 s.
- Move the clock before the capture. Read `!time` on both clients and record it. A clock mismatch between runs breaks lighting comparisons.
- GM chat lines over 136 bytes are dropped. Keep `!exec` lines under 130 bytes.
- Nil-check dynamic entity results in `!exec` lines, for example `GetNPCByID`.

## Tool

`python3 scripts/vana_time.py` prints GM lines. It never connects to a server.
Give its `addtime_seconds` to `vana_step.py --offset`. If that is refused as backward, add one period:
864 s for an airship, 900 s for a chocobo race, 3456 s for a Vana'diel day.

```sh
python3 scripts/vana_time.py now                                  # Vana'diel time, weekday, moon
python3 scripts/vana_time.py to --at 17:00                        # dusk lighting
python3 scripts/vana_time.py to --at 12:00 --weekday lightsday    # elemental day
python3 scripts/vana_time.py to --at 12:00 --moon 0-5             # new moon
python3 scripts/vana_time.py airship bastok --lead 30             # Jeuno departure
python3 scripts/vana_time.py chocobo start --lead 20              # race slot event
python3 scripts/vana_time.py ferry silver_sea 2                   # end of leg 2
python3 scripts/vana_time.py reset weekly                         # Monday 00:00 JST
```

`--lead` is in earth seconds. `--lead-vmin` is in Vana'diel minutes.
Ferry routes: `selbina_mhaura` (Selbina and Mhaura), `open_sea` (Whitegate and Mhaura), `silver_sea` (Whitegate and Nashmau).
Ferry leg 0 is the first row of the route table. Run `python3 scripts/vana_time.py ferry --help` for the range.
Each command prints `addtime_seconds`, both GM lines, and the clock state after the jump.
`--unix T` sets the reference time for tests. It works before or after the subcommand. Run `python3 scripts/test_vana_time.py` for the unit tests.

## Recipes

Scope: S is server-wide (local server only). C is character-local.
Verification is `source` when the formula comes from LSB `73e01519` in `build/lsb-server`, with the file named.
`unverified` has a live check. Run the check once on a local server and then update this table.

| Content | Observed wait | Route | Scope | Saving | Verification |
| --- | --- | --- | --- | --- | --- |
| Jeuno airship departure and boarding | 48 min of timeouts (w40), 66 min (w37) | `vana_time.py airship <city>`, then walk and Talk | S | up to 14.4 min per attempt | Formula: unix mod 864, observed on `xi-trial`. Ships read the offset clock (`ship_handler.cpp`, `earth_time.h`). Unverified: send the line, then check that `0x00E` departs at the predicted second. |
| Airship timetable attendants (Bastok, Kazham, Windurst, San d'Oria) | up to 6 Vana'diel hours, 14.4 min | `vana_time.py to --at HH:MM` for 00:05, 01:00, 03:00, 05:30, 05:55; fixture `transport-timekeeper-clock` | S | up to 14.4 min | `source`: param 0 is `floor(2.4 * ((hour mod 6) * 60 + minute))` (`Bodaway.lua`). Unverified: both clients read the new clock (see Client clock). |
| Ferries (Selbina, Mhaura, Whitegate, Nashmau) | up to 8 Vana'diel hours, 19.2 min | `vana_time.py ferry <route> <leg>` | S | up to 19.2 min | `source`: `transport.lua` `scheduleTable` and `onDockTimekeeperTrigger`. |
| Chocobo race, Chocobet, tote board | 85 min of sleeps | `vana_time.py chocobo start`. Race slots are 900 s: bets close at 47 s, start 359 s, end 555 s | S | up to 15 min per race | `source`: `chocobo_racing/schedule.lua` uses `GetSystemTime`. Unverified: race posting after a jump. Check: run the fixture `getRace` line and read the race number. |
| Chocobo winner payout | wait for the result | `!exec local r=xi.chocoboRacing.currentRaceNo() for p=0,27 do AddChocoboRaceQuills(r,p,1) end` after the race posts, before any clerk talk. The toteboard has 28 pairs, 0 to 27 | S | the whole race wait | From the w78 hand-back. Without quills the ticket reads as an error. Unverified: the line runs as pasted on a local server. |
| One Vana'diel hour (sparkle respawn, hourly NPC states) | 144 s per hour | `vana_time.py to --at HH:MM` | S | 144 s per hour | `source`: clock. Unverified: the sparkle timer uses the Vana'diel clock. Check: `!addtime` one hour and watch the sparkle state. |
| Day, dusk, night lighting; Lower Jeuno lamps; Mhaura sign; open-sky poses | about 57 min to reach a band | `vana_time.py to --at 17:00` (dusk), `--at 22:00` (night), `--at 12:00` (day) | S | up to 57.6 min | `source`: band hours in `vana_time.h`. Unverified: see Client clock. |
| Elemental weekday, moon weekdays | up to 7.7 h for 8 days | `vana_time.py to --weekday NAME --at 12:00` | S | up to 7.7 h | `source`: `vana_time.h`. Unverified: `!time` after the jump names the weekday. |
| Moon phase | up to 80.6 h for 84 days | `vana_time.py to --moon LOW-HIGH --at 12:00` | S | up to 80.6 h | `source`: `moon::get_phase`. Unverified: `!time` prints the same percent. |
| Weather | random, 3 to 30 min per change | `!setweather <0-19>` on the zone, after the zone-in | S (current zone) | the whole wait | `source`: `setweather.lua`. Natural weather re-rolls every 3 to 30 min (`zone.cpp`). Unverified: how long a set value holds. Capture after the 27 s blend. |
| Daily tally, Gobbie box daily bits | up to 57.6 min | `vana_time.py to --at 00:00 --lead-vmin 2`, repeat until the map log shows `Distributed daily tally points` | S | up to 57.6 min | Fixture `gobbie-box-daily-rollover-408`. |
| JST daily reset, weekly reset, conquest tally | up to 7 days | `vana_time.py reset daily` or `reset weekly` | S | up to 7 days | `source`: `earth_time.h` `get_next_game_week`, Monday 00:00 JST. Unverified: the conquest tally runs. Check: map log after the jump. |
| NPC schedules and shops by Vana'diel hour | up to 57.6 min | `vana_time.py to --at HH:MM` | S | up to 57.6 min | `source`: Lua reads `VanadielHour()`. |
| Character timers (regen, recast, cooldown, char-var expiry) | seconds to hours | Seed the char var or row on your leased account with offline SQL or `player:setCharVar`. Do not move the clock. | C | all | `unverified`: depends on the timer. Read its Lua first. |

## Client clock

A running client does not follow a backward `!addtime` jump (implement-08ef-w18, 2026-12-19). One run showed 20:00 on screen at server 16:51.
Re-zone both clients after every jump, then check that both clocks agree before you capture.
`!pos x y z zone` takes a zone id as its fourth argument, not a rotation. Set rotation with `!exec player:setPos(x,y,z,rot)`.
Fixture notes say to set the clock again after each `!zone` or `!pos`. Do the same.

## Sources

- LSB `73e01519` in `build/lsb-server`: `src/common/earth_time.h`, `vanadiel_clock.h`, `vana_time.h`, `scripts/commands/addtime.lua`, `time.lua`, `setweather.lua`.
- `scripts/globals/transport.lua`, `scripts/globals/hobbies/chocobo_racing/schedule.lua`, `src/map/zone.cpp` (`UpdateWeather`).
- [Trial server and GM notes](../../../../docs/trial-server-gm-notes.md), section Server time and weather.
- [Environment](../../bead-cycle/references/environment.md), section Servers.
