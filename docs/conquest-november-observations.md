# November Conquest observations

This trial supplements the October evidence in `conquest-provider-observations.json`.
It does not establish every Conquest provider field or cache lifecycle.

The reference used commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` without local changes.
The executable SHA-256 was `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`.
The game `FFXiMain.dll` SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The baseline profile used a 1280 × 720 window and empty texture and DAT overrides.
Its effective settings matched the baseline record.
The runtime used the control addon and the passive packet observer described below.
The character was Shadecheck, alone in Port San d'Oria.
Its San d'Oria Conquest Points were staged from zero to 12,345 while offline.

After entering the world, `/regionmap` opened the Conquest map directly.
San d'Oria was selected, the help bar identified San d'Oria control, and the points box showed 12,345.
One Escape returned to the world.
The immediate `/rmap` alias also opened the map.
After closing the map and waiting ten seconds, `/regionmap` opened it again.
The ordinary Down input did not visibly select a different region in this trial.
The evidence does not establish all map navigation bindings or region ownership mappings.

In a later baseline trial, Numpad 4, 2, 2 moved the map cursor off a marker.
The help text cleared and a Balance of Power panel showed all three nations in first place.
Numpad 6 then selected Ronfaure and exposed its nearby locations.
The help and Regional Control panel identified beastmen control and dominant influence.
That frame showed the next tally in 148 days and zero Conquest Points.
One Escape returned to the world.
The trial did not record packet callbacks or establish ownership-field encoding.

A passive reference-host observer was installed at the title before character selection.
It recorded 394 packet callbacks with contiguous ordinals: 137 outgoing and 257 incoming.
The selected Conquest packet families appeared once each during world entry.
An outgoing `0x05a` callback preceded an incoming 180-byte `0x05e` callback.
No callback in either selected family occurred inside the marked first-open, alias, or warm-open windows.
The observer reported no errors, dropped rows, or short selected payloads.
All three handlers were removed after export.
Callbacks are observation points; they do not prove network delivery or guest consumption.
The ten-second wait is one warm-path sample, not a cache-expiry measurement.

A same-build control repeated entry with the same character and zero points.
Its selected incoming response differed from the 12,345-point response in two body bytes.
Those bytes held the respective values in the recorded observations.
This is controlled correlation, not proof that every value or provider branch uses that encoding.
The control observer recorded 292 callbacks without errors or drops, then removed its handlers.
An identified November original-binary path registers the observed response family,
copies its body into the available Conquest data, and reads the correlated value for the points display.
The static path and the two live values support that field's role for this build.
The binary evidence and its bounds remain in the reference research artifacts.

The first attempt established the visible scenario, but its packet export was truncated.
The separate retry produced the complete callback record above.
The trial images, identity, settings, callback analysis, and cleanup are under `artifacts/conquest-eq53/`.
The later navigation trial is under `artifacts/ww3q-eq53/regions/`.
The original points and checked character position were restored after the staged reference runs.
The account was offline, and the isolated launcher used a private `USER` directory.

Unresolved cases include ownership-field mapping, untied nation ranks, delayed or missing data,
cache expiry, zone or reconnect behavior, and the mapping of every response field.
Do not infer those values from a uniform ownership fixture.
