# Weather change charts

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000).
No client ran for this chart.

## Drawn weather from s2c 0x057 and 0x00A

Scenario: `La Theine drawn weather against the s2c 0x057 weather id on one server tick`.

### Question

What does the client do with s2c 0x057 (start time, weather id, offset)?
Which weather draws after zone-in, before any 0x057? What draws when the zone lacks the id?

### Rule

s2c 0x057 (payload after the 4-byte header: u32 start time, u16 weather id, u16 offset):

- The client applies it on the next zone update. It does not wait for the start time, and the start time changes nothing drawn.
- While an event is active, the client holds the packet. The last one held applies after the event ends.
- The offset is the fade length in Vana'diel minutes: offset x 2.4 s. Offset 0 switches at once.
- LSB sends a random offset of 4 to 27, so its fades last 9.6 s to 64.8 s.
- A packet whose directory name equals the recorded name of the newest weather changes nothing. Its offset does not shorten or restart a running fade.
- The recorded name is the directory that was found, which can be `suny` (below).

The fade:

- The weight of the new weather rises linearly from 0 to 1 over the fade length.
- The zone lighting records of the old and new weather are blended by that weight.
- At the switch, the client stops the routines under the zone's `weat` directory. It then starts the new weather's auto-start routines. These do not fade.
- At the switch, the new weather's auto-run particle generators start. The old weather's generators stay until the fade ends, then stop.
- A second change during a fade starts from the running blend: the earlier fade continues under the new one.
- A generator of a weather takes the weight only through its per-frame op `0x50` ([Zone lights of a weather](#zone-lights-of-a-weather)).
- A change with offset 0 ends a running fade and removes the older weathers at once.

Zone-in (s2c 0x00A):

- The packet holds two sets: weather, previous weather, start time, previous start time, offset, previous offset.
- The client requests the previous weather with its offset, then the current weather with length 0.
- So the current weather of 0x00A draws at once, with no fade. The times and offsets have no visible effect.

Weather directory:

- The id indexes this list of directory names, from 0: `fine suny clod mist dryw heat rain squl dust sand wind stom snow bliz thdr bolt aura ligt fogd dark`.
- The client looks for the name under the zone area's `weat` directory.
- When the name is missing, it draws `suny` and records `suny` as the name of the new weather.
- So a later `suny` request changes nothing, and a repeat of the missing id starts a new `suny` weather.
- When `suny` is also missing, no new weather starts. The drawn weather stays only when the change fades.
  A change with length 0 has already removed it ([No weather directory](#no-weather-directory)).
- The client repeats the lookup for each child area of the zone, each against its own directory.

### Inputs

- The s2c 0x057 and 0x00A weather fields.
- The event-active flag.
- The zone's `weat` directory.
- The frame time in units of 1/60 s ([Held direction repeat](input-menu-repeat.md#held-direction-repeat)).

### Where read

- Handler of 0x057 `f_1009f3c0` (registered at `0x100946df`). It stores the three fields and sets a pending flag.
- Apply step `f_1009f2f0`, called from the zone update `f_10096640` at `0x10096bbe`. It is gated by the event-active byte `0x10488ff8`.
- The event packets 0x032, 0x033 and 0x034 set that byte (`f_100a0200`, `f_100a03c0`, `f_100a02d0`).
- Zone-in: `f_10094190`, `0x10095100` to `0x10095235`.
- Request `f_10188ac0`. Transition object `f_1018bd70`, destructor `f_1018c1c0`, update `f_1018c3b0`, countdown `f_1018d860` (25 units per frame-time unit).
- Lighting blend `f_1018aa60`. Generator binding callback `0x1018c020`.
- Name table `0x10378c80`, through the pointer pair `0x10378d20` and the setter `f_1018d0b0`.

### Unknowns

- Whether a sound generator's volume follows the weight. 57 of the 283 sound generators under `weat` author op `0x50`; no reader of the factor on the sound side was followed.
- What the player sees of each blended part, and how long each particle lives after its generator stops.
- When the second name table (`fin1`, `sun1`, and so on) is selected. The zone set-up selects the first one.
- Whether an event opcode overrides the weather, and how `f_100940f0` restores it (it reapplies the current id with length 0).

## Zone lights of a weather

Scenario: `Zone point light of a weather set through a s2c 0x057 fade`.

### Question

What does the fade weight scale on a light whose generator sits under `weat`? Which lamp do two sets write?

### Rule

Read statically:

- Per-frame op `0x50` multiplies the element's alpha factor by the weight of the weather that owns the generator. The factor is 1 again at the start of each element update.
- The lamp draw multiplies the authored or tracked power by that factor. It does not multiply the range or the colour by it. So time-of-day and life values of the power are scaled too.
- The camera distance fade uses the same factor, so the two multiply.
- An element whose factor is below 0.01 is not drawn. Its lamp keeps the last values written.
- A generator without op `0x50` keeps its full power until its weather object is destroyed. A new one is at full power from its first draw.
- A destroyed element writes a black lamp.
- The lamp registry has one slot for each light id of the zone's light table. A second generator with the same id writes the same slot. No slot is allocated or evicted during a fade.
- The weights of a second change during a fade are those of [the fade](#rule), and a restart of a running generator moves it to the newest object.

Measured (zone 153, `ki03`, range 300, power 400, authored op `0x50`; sampled each 2.6 s):

- Sunny to clouds: the power falls in a straight line from 400 to 0 in about 39 s. Range and colour do not change.
- Clouds to sunny: the power rises in a straight line from 0 to 400 in about 41 s.
- The lengths fit offsets 16 and 17. The packets' offsets were not read.
- Zone 26 `lt01`, which has no op `0x50`, stays lit for at least 12 s after the change to clouds.

### Data in this install

54 light generators sit under `weat`, in 6 zone files. 18 author op `0x50`: zone 153 (`fine`, `suny`), zone 124, and `ROM3/0/47.DAT`.
In every one of the 6 files at least two sets share a light id.

### Where read

- Op `0x50` handler `0x1004db39`, weight read `f_1004e620`, factor multiply `f_1004e410`.
- Lamp draw `f_10056400` (power `+0x1a0` x `+0x1a4` x `+0x138`, range `+0x1a8` x `+0x19c`), destruction `f_10056390`.
- Draw gate `f_100458f0`. Registry `f_10179be0` (finds a slot by id), `f_10179b00`.

### Unknowns

- Which of two sets writes a shared lamp last during a fade.
- A second change and a power track during a fade were not measured.

## No weather directory

Question: a zone ships neither the requested weather directory nor `suny`. What lights the scene?

### Rule

- Each zone entry makes a new zone environment. Its record starts as a fixed default.
- The current weather of 0x00A has length 0. It removes the previous weather first. When the lookup then finds nothing, no weather object exists.
- An environment without an object keeps the default record. The last zone's light and the other weather directories of the zone are not used.
- The default record, in the units of a weather record:

| Field | Value, terrain and actor block alike |
| --- | --- |
| Sun, moon, ambient and fog colour | 128 for each channel |
| Diffuse multiplier | 1.0 |
| Fog start and end | 80 and 100 |
| Far clip | 100 |
| Indoor flag | clear |
| Sky bands | 0, so no dome |
| Background colour | black |

- The usual tint and ambient rules apply to these colours.
- The sun and moon light both point straight down. Their directions do not follow the clock while no object exists.
- A weather that starts from no object has no older weather to blend with. It shows at full weight at once.
- The lookup searches the zone's `weat` directory and below, and no other directory.
- Each area directory (`ev01`) makes the same lookup in itself. So an area can find `suny` while its zone finds nothing.

### Checked against recorded frames

- Zone 9, server weather 0: `docs/psoxja-room-weather-paired-implement-2d89-20261228.json` reads no object.
- Zone 78 ships only `dark`. With no weather icon the reference shows neutral grey light (`artifacts/implement-d433-w270/78/z78b_ref.png`).
  With the Darkness icon it draws the `dark` record (`artifacts/implement-d433-w277/78/z78c_ref.png` and its draw log).

### Where read

- Default record at `0x1065dc10`, filled by the root environment constructor `f_1018c740`. Child constructor `f_10188970`.
- Record bind `f_10189690` (a null record takes the default). Object removal `f_1018c1c0`.
- Preset directions and colours from `0x1037895c`, copied by `f_10188620`. Update without an object `f_10188bd0`.
- Resource lookup `f_100724c0`. Fade without an older object `f_1018c3b0`.

### Zones without `suny` in the installed game

- `docs/zones-without-fallback-weather-implement-2d89-w34-20261228.json` lists the directories of each zone.

### Unknowns

- Light directions after a length 0 change drops a live weather in the same zone. The last computed directions appear to stay.
