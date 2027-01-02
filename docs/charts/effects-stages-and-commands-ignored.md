# Effect stages and generator commands that Kuluu ignores

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000). No client ran and nothing was built.

## Question

Which effect scheduler stages and particle generator commands do the installed files use, while Kuluu does nothing with them?
What does the reference do with each one?

## Where it was read

- Stage dispatcher `0x10057FB0`, table `0x1005DC1C` (first stage 2), default exit `0x1005AC96`.
- Generator life `0x100496F0`, table `0x1004A814` (4 to 0x17). Creation `0x1004E8D0`, table `0x1005247C` (1 to 0x9E).
- Update `0x1004A980`, table `0x1004E03C` (1 to 0x6E). Expiry `0x1004E720`, table `0x1004E8B4` (1 to 6).
- A command outside its table, or on the default exit, does nothing.
- Track sampling: `0x10054500` and `0x100547A0`. An angle track goes through `0x10047BB0`: its values are half turns.
- Counts: `scripts/effect_command_scan.py`, stored as `artifacts/implement-2d89-w281/effect-command-counts.json`.
- Files with a routine or generator, by class: monster or model 16445, other 5689, monster skill 2508, weapon skill 2215, ability 650, zone 554, spell 512, event scene 303, item 223, pet skill 145, global 1.
- "other" holds equipment, emote and event motion files. The per-race weapon skill and dance files count as weapon skill and ability.
- Kuluu state: read in `ffxi-dat` (`scheduler.rs`, `particle_gen.rs`) and `kuluu-render-effects`.

## Rule: differences that a player can see or hear

An update command and its creation command are one row. The creation command is in brackets.

| Files | Classes | Command | Reference effect | Handler | Kuluu | Bead |
| ---: | --- | --- | --- | --- | --- | --- |
| 1466 | weapon skill 1076, ability 171, other 137, monster skill 78, monster or model 4 | stage `0x2C` | A coloured ribbon follows the blade of a weapon skill or dance. It uses a kind `0x54` resource. | `0x1005A432` | drawn by `scheduler_runtime/weapon_trace.rs`; no paired trial. See [the ribbon](#the-weapon-trace-ribbon-stage-0x2c) | kuluu-next-dwfc.4.54 |
| 681 | zone 305, weapon skill 227, monster or model 70, monster skill 46, other 22, spell 6, ability 3, global 1, item 1 | creation `0x8F` | The part takes the light of the area where its attached actor stands. | `0x1004F40E` | applied since 2026-12-30; no trial. See [the light](#light-at-the-attached-actor-creation-0x8f) | kuluu-next-dwfc.4.59 |
| 637 | weapon skill 260, monster skill 119, other 108, spell 50, zone 40, item 24, ability 15, monster or model 11, pet skill 9, global 1 | update `0x36` | The highlight on a mesh turns about y with a life track (creation `0x5A`). | `0x1004BDBE` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.56 |
| 555 | weapon skill 221, monster skill 150, other 77, ability 74, pet skill 10, monster or model 8, item 7, zone 5, spell 3 | update `0x58` | The z spin rate follows a life track (creation `0x78`). | `0x1004CB85` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.55 |
| 413 | monster or model 400, other 13 | stage `0x9A` | Sets or clears the flag that stops the auto-run effects of a model at its next load. See "Body stages". | `0x1005C58B` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.67 |
| 398 | other 220, monster skill 89, weapon skill 53, monster or model 16, spell 10, item 4, pet skill 3, zone 2, ability 1 | generator life `0x07` | The base radius of the spawn ring follows a track. | `0x10049C86` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 344 | zone 223, monster or model 70, other 43, weapon skill 7, item 1 | update `0x53` | A glow dims with the hidden share of its centre, or goes out. | `0x1004AFB4` | applied since 2026-12-30; no trial. See [the hidden share](#hidden-share-of-a-glow-update-0x53) | kuluu-next-dwfc.4.58 |
| 326 | other 179, monster skill 76, weapon skill 44, ability 14, spell 6, pet skill 4, item 3 | generator life `0x0F` | The attach frame turns about y, so the spawn point circles the actor. | `0x1004A236` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 275 | ability 147, other 41, weapon skill 36, zone 22, monster skill 19, monster or model 6, spell 3, pet skill 1 | update `0x55` | The V scroll rate of the texture follows a life track (creation `0x75`). | `0x1004C9DD` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.55 |
| 249 | weapon skill 98, other 67, monster or model 42, monster skill 37, ability 2, zone 1, spell 1, pet skill 1 | update `0x56` | The x spin rate follows a life track (creation `0x76`). | `0x1004CA6B` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.55 |
| 203 | monster skill 80, other 39, spell 28, weapon skill 28, zone 12, pet skill 7, monster or model 6, ability 3 | update `0x35` | The highlight turns about x (creation `0x59`). | `0x1004BD9D` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.56 |
| 200 | ability 75, monster skill 43, zone 28, other 25, weapon skill 21, pet skill 3, monster or model 3, spell 2 | update `0x54` | The U scroll rate follows a life track (creation `0x74`). | `0x1004C95A` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.55 |
| 163 | spell 40, monster skill 38, weapon skill 36, other 24, zone 15, monster or model 4, ability 3, pet skill 2, global 1 | update `0x37` | The highlight turns about z (creation `0x5B`). | `0x1004BDDF` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.56 |
| 154 | weapon skill 45, monster skill 38, monster or model 33, other 23, spell 5, event scene 5, item 3, zone 1, ability 1 | update `0x57` | The y spin rate follows a life track (creation `0x77`). | `0x1004CAF8` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.55 |
| 123 | zone 123 | creation `0x6B` | The sound comes from the point of a rail that is nearest to the camera eye: [chart](effects-sound-rail-and-height.md). | `0x100364E0` | follows the rail since 2026-12-30; no trial | kuluu-next-dwfc.4.61 |
| 114 | other 113, event scene 1 | stage `0xB0` | Ends the camera route of the named resource. It stops no sound: [chart](effects-routine-camera-end-and-scene-sounds.md). | `0x1005A12C` | ends the route since 2026-12-30; no trial | kuluu-next-dwfc.4.65 |
| 92 | other 52, monster skill 15, weapon skill 11, ability 7, zone 2, pet skill 2, spell 1, item 1, monster or model 1 | generator life `0x0C` | The base position y follows a track. | `0x10049FEE` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 88 | monster skill 51, other 17, pet skill 11, weapon skill 6, spell 1, ability 1, event scene 1 | creation `0x7B` | Offsets the two end points of a beam between two actors, and so its length. | `0x10053E60` | applied since 2026-12-30; no trial. See [the beam](#beam-end-points-creation-0x7b) | kuluu-next-dwfc.4.62 |
| 78 | zone 25, other 24, event scene 14, monster skill 7, monster or model 6, item 1, weapon skill 1 | creation `0x92` | A sound counts the height difference once. Without it an attached sound counts it three times: [chart](effects-sound-rail-and-height.md). | `0x10050291` | handled since 2026-12-30; no trial | kuluu-next-dwfc.4.61 |
| 76 | monster or model 76 | stage `0xB7` | Sets the race (1 to 8) of a trust and keeps it over server updates. See "Body stages". | `0x1005C1FB` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.69 |
| 56 | zone 51, pet skill 2, monster skill 2, other 1 | update `0x64` | The part leans while its path bends (creation `0x87`). See [banking](#banking-creation-0x87-update-0x64). | `0x1004B249` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.60 |
| 52 | other 26, monster skill 14, weapon skill 10, spell 1, pet skill 1 | generator life `0x0B` | The base position x follows a track. | `0x10049F8A` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 44 | weapon skill 17, other 13, monster or model 8, monster skill 4, pet skill 1, item 1 | generator life `0x06` | The random part of the spawn radius follows a track. | `0x10049C20` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 43 | monster or model 43 | stage `0x6E` | Moves the body forward along its heading at 8 to 12 yalms per second. See "Body stages". | `0x1005AEE0` | applied since 2026-12-30; trial for a chocobo only | kuluu-next-dwfc.4.75 |
| 42 | weapon skill 21, monster skill 11, spell 4, other 3, zone 1, pet skill 1, item 1 | update `0x24` | The strength of a distortion follows a life track (creation `0x39`). | `0x1004C705` | applied since 2026-12-30; no trial. See [the strength](#strength-of-a-distortion-creation-0x39-update-0x24) | kuluu-next-dwfc.4.64 |
| 42 | monster or model 42 | stage `0xB8` | Lets the actor take a motion from the file of the running routine first (`0x100CD9AB`). See "Body stages". | `0x1005C49B` | No difference: Kuluu does this for every actor | kuluu-next-dwfc.4.69 |
| 39 | monster or model 39 | stage `0x9E` | Selects the body point that the target arrow points at. See "Body stages". | `0x1005C709` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.68 |
| 34 | weapon skill 16, other 11, monster skill 7 | generator life `0x09` | The y rotation of the spawn ring follows a track. | `0x10049DA5` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 26 | zone 23, other 3 | update `0x68` | The z rotation follows the time of day (creation `0x8D`). | `0x1004CE53` | applied since 2026-12-30; no trial. See [the turn](#turn-by-the-time-of-day-updates-0x61-and-0x66-to-0x68) | kuluu-next-dwfc.4.63 |
| 25 | other 21, zone 3, monster or model 1 | creation `0x9E` | A sound ignores the height difference: [chart](effects-sound-rail-and-height.md). | `0x100502B1` | handled since 2026-12-30; no trial | kuluu-next-dwfc.4.61 |
| 25 | other 15, event scene 7, monster skill 3 | stage `0x8B` | Stops the sound effect of one of eight slots, at once: [chart](effects-routine-camera-end-and-scene-sounds.md). | `0x1005B97E` | stops the sound since 2026-12-30; no trial | kuluu-next-dwfc.4.66 |
| 25 | monster skill 8, monster or model 8, other 6, weapon skill 1, item 1, zone 1 | generator life `0x05` | The speed relative to the ring follows a track. | `0x10049BBA` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 24 | monster or model 14, other 7, monster skill 3 | generator life `0x0D` | The base position z follows a track. | `0x1004A052` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 24 | zone 24 | update `0x67` | The y rotation follows the time of day (creation `0x8C`). | `0x1004CDE4` | applied since 2026-12-30; no trial. See [the turn](#turn-by-the-time-of-day-updates-0x61-and-0x66-to-0x68) | kuluu-next-dwfc.4.63 |
| 24 | other 13, event scene 8, monster skill 3 | stage `0x8A` | Plays a sound effect and holds its voice in one of eight slots: [chart](effects-routine-camera-end-and-scene-sounds.md). | `0x1005B8A0` | plays the sound since 2026-12-30; no trial | kuluu-next-dwfc.4.66 |
| 19 | other 16, monster skill 2, global 1 | stage `0x48` | Draws the scene behind the body of the source actor on that body, shifted, while the body is transparent. See "Body stages". | `0x1005B447` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.74 |
| 19 | event scene 19 | creation `0x8A` | A sound beyond its far distance stays at the lowest level and does not end: [chart](effects-sound-rail-and-height.md). | `0x10050274` | handled since 2026-12-30; no trial | kuluu-next-dwfc.4.61 |
| 16 | weapon skill 7, other 6, monster or model 3 | update `0x39` | The highlight green follows a track (creation `0x5D`). | `0x1004BE00` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.56 |
| 14 | monster or model 14 | stage `0xAD` | Selects the body point that a lock on the actor aims at. See "Body stages". | `0x1005C769` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.76 |
| 11 | weapon skill 7, other 3, monster skill 1 | generator life `0x08` | The z rotation of the spawn ring follows a track. | `0x10049CEC` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.57 |
| 11 | other 8, monster or model 3 | update `0x3A` | The highlight blue follows a track (creation `0x5E`). | `0x1004BE00` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.56 |
| 10 | monster or model 9, monster skill 1 | stage `0xAC` | Selects the death routine: `dead` or `1ead`. | `0x1005C1CB` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.70 |
| 9 | other 6, monster or model 3 | update `0x38` | The highlight red follows a track (creation `0x5C`). | `0x1004BE00` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.56 |
| 9 | other 9 | stage `0x7F` | Moves a stored actor value to 0 or `0x80` over the duration. No drawing code reads it. | `0x1005BA4B` | No difference: nothing reads the value | kuluu-next-dwfc.4.70 |
| 8 | other 8 | stage `0xB4` | Raises the name and the target arrow for the duration. See "Body stages". | `0x1005C81D` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.68 |
| 7 | monster or model 7 | stage `0x99` | Sets one size factor for all three axes of the body (1.25 or 1.5). See "Body stages". | `0x1005C46B` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.68 |
| 7 | monster or model 7 | stage `0xBC` | Makes a step of each landing foot for the duration, also on a dead actor. See "Body stages". | `0x1005C601` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.70 |
| 7 | monster skill 3, ability 2, item 2 | creation `0x94` | Takes the point list of the parent generator. No parent in the 7 files has one, so nothing changes. See [the list](#shared-point-lists-creation-0x94-and-0x89). | `0x1004FED3` | not needed; the empty list name is applied since 2026-12-30 | kuluu-next-dwfc.4.71 |
| 7 | other 4, zone 2, item 1 | update `0x31` | The y velocity follows a life track (creation `0x51`). Only 1 file has the position step it needs. See [velocity tracks](#velocity-tracks-creation-0x50-to-0x52-update-0x30-to-0x32). | `0x1004C392` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.71 |
| 6 | other 6 | creation `0x89` | Would take the point list of another resource. Its generators never start. See [the list](#shared-point-lists-creation-0x94-and-0x89). | `0x1004EA4D` | not needed | kuluu-next-dwfc.4.71 |
| 5 | other 5 | stage `0xB6` | Shows the hand weapons of an actor that is not engaged at its next idle, walk or run motion. See "Body stages". | `0x1005BF36` | applied since 2026-12-30; no trial | kuluu-next-dwfc.4.77 |

- Creation `0x72` scales its order offset by the size of the target: see [the order offset](#order-offset-on-a-large-target-creation-0x72).
- Stage `0x7C` and `0x7D` (7 files) start a weather and set the clock (`0x1005801E`, `0x10058005`).
  Only the title and lobby scenes (files 23 to 26, 616, 617 and 619) use them, so no Bead was made.
- Stage `0x24` (1485 files) starts the swing routine of the current result. Kuluu starts the swing from the action packet.
  See [the swing choice](combat-light-shot-weapon-swap.md).

## The weapon trace ribbon (stage `0x2C`)

Read from: stage `0x1005A432`, constructor `0x1001B890`, update `0x1001BC80`, ageing `0x1001C260`, curve `0x1001C8E0`,
frame matrix `0x100D4A20` to `0x1002A900`, draw `0x1001C930`, task end `0x10060B30`, actor release `0x10060AC0` and `0x10060AF0`.
A scan of the installed files checked both layouts: 4857 resources and 2330 stages.

### Resource kind `0x54`

| Offset | Type | Meaning |
| --- | --- | --- |
| `0x00` | u8 | number of samples |
| `0x01` | u8 | samples for each second of motion: 30 (4665 files), 15, 60 or 120 |
| `0x02` | 2 bytes | not read |
| `0x04` | 3 x f32 | scale of x, y and z |
| `0x10` | u8 | motion frame of the first sample, at 30 frames each second |
| `0x11` | u8 | last motion frame; not read |
| `0x12` | u8 | motion length in frames |
| `0x14`, `0x18` | u32 | start of the points of edge A and of edge B |

A point is four i16. The first three times the scale give x, y and z. The fourth is not read.
Edge A is the outer edge, toward the tip of the blade.

### Stage (22 words)

| Offset | Type | Meaning |
| --- | --- | --- |
| `0x04`, `0x06` | i16 | delay and duration |
| `0x08` | name | resource name; its first three characters select |
| `0x0C` | u32 | not used |
| `0x10`, `0x14` | 4 x u8 | red, green, blue and alpha of edge A and of edge B |
| `0x18` | 4 x f32 | loss of red, green and blue on both edges, and of alpha on edge A |
| `0x28` | 4 x f32 | only the fourth has an effect: the loss of alpha on edge B |
| `0x38`, `0x3C` | f32 | how far edge A moves toward B, and B toward A |
| `0x40` | f32 | hold of red, green and blue, in sixtieths of a second |
| `0x44` | u32 | not 0: the ribbon has a middle line of colour A |
| `0x48` | 3 x f32 | stored; no reader found |
| `0x56` | u16 | speed in percent; 0 is 100 |

### Rule

- The first resource of that name in the files of the actor is used. Without one the stage does nothing.
- The path clock runs `motion length x percent / duration` frames for each sixtieth of a second. The duration sets only this speed.
- A sample waits until the next one is due. The last one waits for the time of a sample after the end.
- A sample is placed when it is taken: a quarter turn about y, then skeleton reference 0 with its joint in the current pose.
  It stays at that place in the world. Without a model the ribbon does not advance.
- The last three samples control a uniform quadratic B-spline. Each new sample adds four sections, at t 0.25, 0.5, 0.75 and 1.
- One ageing step follows each added section. A frame that takes no sample runs one step. So ageing counts frames, not time.
- A step moves the edges together and takes the alpha loss. After the hold it also takes the red, green and blue loss.
- A pair of neighbours ends when both are narrower than 0.005, or when the alpha sum or the colour sum of its four corners is 0.
  The ribbon loses its oldest section for each such pair. It ends with one section left. It holds at most 80.
- Draw: world space, no texture, vertex colour, additive by source alpha, depth test without depth write, no fog, no light, both faces.
  It sorts with the transparent list by the view depth of the newest point of edge A.
- The ribbon is a task of the source actor. The end or stop of the routine does not end it. The release of the actor does.

### Differences and unknowns in Kuluu

- Kuluu ticks a ribbon 30 times each second at every frame rate, which is the reference rate.
- Kuluu ends a ribbon of fewer than three samples when they are used up. The reference keeps it, and it never draws.
- Kuluu applies the Config > Effects filter of the routine to the ribbon. The reference filter on this stage was not read.
- 48 stages name a resource that is not in their own file (such as 2079, 5078 and 50329). Kuluu then looks in the model of the actor
  and in the global effect file. The reference order between the files of an actor was not checked.
- A section of zero width was not checked in the reference.

## Life tracks

A creation command or a generator command binds a keyframe track by name. An update command applies it.
The curve word of the record selects linear (low four bits 0) or eased sampling. The last float of the record has no reader.
One step is the frame step of the reference: 2 at 30 frames per second, so a rate is a change per frame at 60 Hz.

### Scroll and spin rates (updates `0x54` to `0x58`)

- The progress is the used share of the element life after the step. Update `0x0E` computes it, and each installed list holds it first.
- `0x54` and `0x55` add sample x step to the texture offset U and V, and keep the offset inside 2 texture turns.
- `0x56`, `0x57` and `0x58` add angle x step to the rotation x, y and z. The angle is the sample in half turns. A constant value v is 30 v turns per second.
- The creation commands `0x74` to `0x78` store only the track and the curve. There is no start value and no random part.
- A missing track adds 0. The spin tracks do not need update `0x05`.
- All these commands add, so their order against the constant scroll (`0x27`, `0x28`) and the constant spin (`0x05`) has no effect.
  1349 of 1837 scroll uses also have a constant scroll. The track then changes the speed.
- One element combines a rate with an absolute track: file 51097 `ksn1`. There the absolute `0x1C` comes first.
- Kuluu takes the sample of each 30 Hz tick for each part of that tick, so the sum is the same at each frame rate.

### Generator tracks (life `0x05` to `0x09`, `0x0B` to `0x10`)

- The generator runs these commands in each update, before it makes new elements. They go on after the window while an element lives.
- `0x05` to `0x0D` write the creation records of the generator. A new element takes the value; a live element keeps its own.
  The progress is the age before the update divided by the window. It stops at 1, and is 0 without a window.
- `0x05` writes the speed of creation `0x08`. `0x06`, `0x07`, `0x08` and `0x09` write creation `0x1F`: random radius, fixed radius, z turn, y turn.
  `0x0B`, `0x0C` and `0x0D` write the base position of creation `0x01`. The turns are in half turns.
- A track that is not found writes 0. Without the creation record the command does nothing.
- `0x0E`, `0x0F` and `0x10` turn the attach frame about the x, y and z axes of the world, in half turns, after the actor rotation. The place stays.
  Their progress is the age divided by the window plus the element life.
- Before the turn, the command builds the whole frame again from the actors. So the frame has the place and facing of this update, whatever life `0x11` selects.
- An element with a birth frame keeps its frame. Each other element turns with the generator.
- Attach mode 0 has no frame turn. No installed generator has two frame turns, or a frame turn and creation `0x7B`.
- Each installed user has a source window of 0 in the file, so the window is the duration of its routine stage.
  Three auto-run uses have no window: `gho3` in files 70850 and 70870, and `bar4` in file 70461.

### Highlight tracks (updates `0x35` to `0x3A`)

- `0x35`, `0x36` and `0x37` replace the x, y and z angle of the creation `0x55` vector in each update. The value is in half turns.
- `0x38`, `0x39` and `0x3A` replace its red, green and blue: value x 255, without the fraction, and 0 for a value below 0.
- The authored angle or colour replaces key 0 of its track. A track that is not found writes 0. The progress is that of the element.
- The angles have an effect only with bit 0 of the `0x55` flags. 2131 of 2140 generators with an angle track have it.
  Without the bit, the highlight has a fixed angle, and the element colour over 128 scales the highlight colour.
- About half of the generators have more than one live element, so Kuluu gives each element its own angle and colour.
- The test at `0x10041521` does not select a second vector. It selects the alpha operation of the texture stage.

## Turn by the time of day (updates `0x61` and `0x66` to `0x68`)

Read from: handlers `0x1004CC12`, `0x1004CD74`, `0x1004CDE4` and `0x1004CE53`, track `0x1003DF10`, day fraction `0x1065DCCC`.

- Creation `0x8B`, `0x8C` and `0x8D` bind a track for the x, y and z angle, and updates `0x66`, `0x67` and `0x68` write it.
  The angle is the sample at the fraction of the Vana'diel day, in half turns. It replaces the angle in each update.
- Creation `0x83` with update `0x61` adds the same kind of sample to the x angle, multiplied by the frame step, as `0x56` does with a life track.
- The day counts once. This function does not read the repeat count of the record. A track that is not found gives 0.
- All elements of one generator have the same angle at one hour, whatever their age.
- Users: `0x66` 34 generators of Newton Movalpolos and zone 13 (wheels, `d_go/effe/whee`, eased), `0x67` the clouds `cld3` and `cld4` of zone 29 and others,
  `0x68` 297 generators, mostly the comet `com1` to `com5` (zone 80), `0x61` the cycle lights `cly1` and `cly2` of file 344.
- Kuluu applies them in `particle_sim/day_turn.rs`. A new element has its authored angle until its first update.

## Strength of a distortion (creation `0x39`, update `0x24`)

Read from: handler `0x1004C705`, class functions at slot `+0x34`, class choice in creation `0x01` (`0x10050D92`, tables `0x1005271C` and `0x10052754`).

- The sample over the element life replaces the haze offset that creation `0x32` wrote (element `+0x194`). A track that is not found gives 0.
  So the picture behind the element moves by more or less over the life. The alpha track is a different value.
- For the billboard kind `0x0B`, the class depends on the setup word. With bit `0x100000` the mesh is a distortion model, and the track sets its offset.
  Without the bit the class function does nothing. All 48 billboard uses in the sampled files have a mesh resource and the bit was set in each record that was read.
- Kinds `0x22` (built-in quad, 19 uses), `0x24` (ring, 12) and `0x1D` (weighted mesh, 1) have the same rule.
- All track values that were read rise from 0 to a peak of 0.18 to 1 and fall again. Creation `0x32` is present in each of them.
- Kuluu: `particle_sim/distortion_strength.rs`. The quad and the mesh share it. The class of kind `0x24` stores the value at another place (`+0x1B6`);
  that it is the same offset was not followed to the draw.

## Order offset on a large target (creation `0x72`)

Read from: `0x10051D23`, actor size `0x100D0A80` (slot `+0xA0`), class test against `CXiSkeletonActor`.

- The order offset of a new element is `value 1 x (1 + (size - 1) x value 2)`. A value 2 of 0 counts as 1.
- The size is the height of the first box of the target skeleton, times its scale, divided by 1.9. A person has about 1.
- The rule needs a target with a skeleton. The attach mode has no effect on it. Otherwise value 1 stays.
- The command is not rare: 30402 generators in 2967 files have a value 2 other than 0 (1.0 in 23588 and 0.5 in 4902 of them).
  The others with the command have a value 2 of 0, so they scale fully too.
- An effect with offset -1 on a target of size 3 sorts 3 yalms nearer to the camera, not 1. So it stays in front of a large body.
- Kuluu scales the offset once, when a routine starts the generator. The reference does it for each element.
- The target is that of the generator itself (`0x1003B700`), so the way a generator starts decides:

| Start | Target | Order offset |
| --- | --- | --- |
| A routine stage | the target of the routine | scaled |
| A model that starts its generators by itself (`0x10085060`) | none; the actor is the source | value 1 |
| A child that a parent element clones (creation `0x44`, `0x53`, `0x6A`; `0x1004EE4A`) | that of the parent | scaled |
| A linked (creation `0x3C`) or expiry child, which runs in place, with creation `0x45` | copied from the parent (`0x1004F8E5`) | scaled |
| The same without creation `0x45` (10 links and 8 expiry children with `0x72`) | none | value 1 |

- Not read: the footstep generators and the generator `i900` of an actor (`0x100D63F0`, `0x100D64D0`), whose target is the actor itself.

## Velocity tracks (creation `0x50` to `0x52`, update `0x30` to `0x32`)

Read from: creation `0x1004E986`, `0x1004E9C7`, `0x1004EA09`; update `0x1004C31C`, `0x1004C392`, `0x1004C406`.

- Each update replaces one axis of the element velocity with the sample at the life progress. The first key reads as 0.
- The velocity belongs to update `0x02`, the position step. Without that command, the track does nothing.
- 3 files have both: 56593 (y), 70757 and 83915 (x). Files 222, 60905, 60906, 67419, 70881 and 83926 have a track and no position step.
- Every installed generator puts the position step before the track, so the first step takes the birth velocity.
- The element keeps no birth velocity or acceleration on a tracked axis.
- Creation `0x50` and `0x51` also copy the x or y birth velocity to z, which looks like a mistake in the client.
  The largest copied value is 0.0001 yalms a frame (file 56593). Kuluu does not copy it.
- Assumed: the third word of the track state, which no command writes, is 0. The update adds it to the sample.

## Shared point lists (creation `0x94` and `0x89`)

Read from: `0x1004FED3`, `0x1004EA4D`, update `0x65`, resource search `0x10048220`.

- `0x94` copies the list of creation `0x4E` from the generator of the parent element, when both have a `0x4E`.
  In the 7 files no parent has one, and in files 56597 and 56600 the generator has no parent. So the command changes nothing.
- `0x89` hands a list to the next `0x4E` or `0x4F`. Its generators (`br00`, `br01`, `g000`) are named only by an update `0x65`,
  and that update does nothing. So they never start, and the command has no effect.
- What the 7 files with `0x94` do show is their `0x4E` without a list name. See the next section.

## A command without a name

Read from: resource search `0x100722C0`, resolver `0x10048220`.

- The generator loader looks for the resource of each binding command by kind and name. It starts in the directory of the generator
  and then takes each enclosing directory.
- A name of zero matches every resource of the kind. So the command takes the first one of the directory in file order.
- Only a command that the loader resolves without a test follows this rule. Creation `0x54` and `0x55` skip a zero name.

| Files | Command | Effect |
| ---: | --- | --- |
| 25 | creation `0x2D` | alpha track. Files 190, 209, 3178 to 3187, 5021, 5024, 5038 and others |
| 9 | creation `0x2C` | blue track. Files 5078, 33237 and its races, 50288 |
| 7 | creation `0x4E` | point list: the elements start on the points. Files 4644, 4748, 56597, 56600, 86948, 87269, 87270 |
| 6 | creation `0x27` | x scale track. Files 3234 to 3238, 49572 |
| 3 | creation `0x63` | alpha by the time of day. Files 104, 144, 83920 |
| 1 | creation `0x2A` | red track. File 644 |

- Files 4644, 4748 and 86948 hold the list `3poi`. The other four hold none, so the search goes on outside the file.
  Kuluu then takes the first list of ROM/0/0.DAT, `sann`. Unknown: whether another loaded file comes first in the reference.
- Kuluu treated these commands as absent before 2026-12-30. The counts are in `artifacts/implement-2d89-w293/nameless-commands.txt`.

## Cases inside the stages that Kuluu handles

Counted with `scripts/effect_command_scan.py` (`case:` and `follow:` keys), in `artifacts/implement-2d89-w293/effect-case-counts.json`.

| Stage | Case | Files | What it does | Kuluu | Bead |
| --- | --- | ---: | --- | --- | --- |
| `0x27`, `0x1005C954` | flag 1 | 21 | the path gives the position; without it the path would add to the position | flag 1 is in every record | - |
| | flag 8 | 18 | forward; without it the path runs from its end | same | - |
| | flag 2 | 19 | the ship turns and tilts along the path | the tilt was missing, applied since 2026-12-30; no trial | kuluu-next-dwfc.4.79 |
| | flag 4, flags `0xF0` | 0 | flag 4 stops the tilt; `0xF0` is not used | not needed | - |
| | easing 0, 1, 2, 4 | 21 | linear, sine, 1 - cosine, cosine blend; easing 3 and a track name do not occur | same | - |
| `0x5E` and `0xBF`, `0x1005AB63` | authored 0 | 443 | speed, damper and timer of the level table | same | - |
| | authored 1 | 6 | speed, damper and timer of the record | same | - |
| | reversed | 16 | pulls, and swaps the front and rear clips | same | - |
| | all | 443 | the shove timer sets the length of the knock-down | uses the speed word: 12 frames | kuluu-next-dwfc.4.80 |
| `0x73`, `0x1005946D` | named | 1284 | no case word; the last word is 0 in all 2235 records | same | - |
| `0x9F`, `0x1005C739` | 9 reference points | 30 | the reference point of the name | same for each number | - |
| `0xA9`, `0x1005B392` | mode 0 | 1 | turns the actor to three angles | same; no other mode occurs | - |
| header `0x200`, `0x10044AE0` | own frame | 327 | the elements follow the actor | was missing, applied since 2026-12-30; no trial | kuluu-next-dwfc.4.78 |
| | shared frame | 409 | the elements blend the frame of the generator again | see the section below | - |

The authored and level cases of `0x5E` overlap in no file. The file counts of one stage can add up to more than its files.

## Elements that follow the actor (generator header bit `0x200`)

Read from: `0x10044AE0`, `0x100473F0`, `0x10053DD0`, `0x10053C80`, and creation `0x01` at `0x100511C6`.

- With bit `0x800000` of creation `0x01`, each element copies the frame of its generator at birth. Other elements share the frame of the generator.
- Life command `0x11` moves the frame of the generator to the attach point: bit 0 the position, bit 1 the rotation, the next 8 bits the rate.
- With header bit `0x200`, each update of each element runs the same command on the frame of that element.
- So an element with its own frame follows the actor with the bit, and stays where it was born without it.
- The word is `0x3FD` in most files: the position follows at once and the rotation of the birth stays.
- Player effects with it: Boost, Warcry, Blood Weapon, Mighty Strikes, the spike and bar spells, and many hit effects.
- A shared frame moves once more for each element. At rate 255 this changes nothing.
  8 files or fewer have a lower rate (`0x181`, `0x1F5`, `0x1F7`, `0x203`), so their frame closes in faster with more elements. Not built.
- Sun and moon elements already keep their birth rotation and follow the position. Unknown: the turn of those with word `0x3FF`.

## Slope of a ship on its path (stage `0x27`, flag 2)

Read from: `0x1005E890`, `0x1005E9C0`, `0x1005EEF0`, model rotation `0x100C47F0`, model matrix `0x100C4B50`.

- The stage takes the step from the last point of the path to this one.
- The yaw is the authored angle less the bearing of the step. The tilt is the slope of the step. The roll is 0.
- A step of less than 0.1 yalms on the ground changes neither, except the first.
- The model tilts about its own z axis first and then turns. An angle of pi in the record also turns the tilt around.
- The drawn rotation closes 1/8 of the rest in each frame. Kuluu takes the angles at once, for the yaw too.
- The paths of files 31004 to 31006, 31009 to 31016 and 31022 climb or fall. The steepest parts are 6 to 16 degrees, and 26 in file 31022.
- Unknown: whether the model tick keeps the written rotation of a ship (`0x100A57F0` copies the older one without a status bit).
  The yaw takes the same way, and a paired trial saw it follow the path (`docs/transport-spline-paired-observations-survey-8d0c-w11-20261207.json`).

## Length of a knock-down (stage `0x5E`)

Read from: `0x1005AB63`, `0x100AA940`, `0x100AAB70`, `0x100CA8C0`, level table `0x1035CC60`, status tables `0x1005DF2C`, `0x100CA950` and `0x100AAAE8`.

- The stage starts clip `bf0?` or `bb0?` with a blend of 12 frames in and out.
- The stand-up clip is the same name with `1` as its third letter. It starts in the update in which the shove timer passes 0, and plays once with a blend of 12 in and 24 out.
- The timer is 5, 5, 10, 18, 30, 35 and 45 frames for levels 1 to 7, or the last value of an authored record (0 counts as 1).
- The victim still slides then, because the ease-out comes after the timer.
- The knock-down clip has no loop limit at the levels, and takes its loop count from the authored timer.
  All `bf0?` and `bb0?` clips have 2 frames, so they show one pose until the stand-up. The `bf1?` and `bb1?` clips last 36 or 40 frames.
- Both clips play only at the server statuses 0, 1, 7, 33 (rest), 47 (sit), 48 (ranged) and 63 to 83 (chairs). The status counts when the clip starts.
- The shove does not start at statuses 2 and 3 (defeated), 5 and 85 (mounted), or 38 to 43, 50 to 53 and 56 to 62 (fishing).
- Kuluu follows this rule. An authored shove that ends before its timer starts the stand-up at its end.
  The reference then starts none, as far as the code was read.

## Hidden share of a glow (update `0x53`)

Read from: handler `0x1004AFB4`, box and rule `0x1004A870`, depth query `0x1006C280`, `0x1006C300`, `0x1006C530` and `0x1006C8B0`.

- The payload is the half size of a cube and a gain. The cube is around the element, with its faces parallel to the axes of the camera.
- The eight corners are projected. The test area is the rectangle of whole pixels around them, cut off 256 pixels beyond the screen.
  The test depth is the depth of the nearest corner.
- The query compares 64 points in the rectangle with the scene depth, as the sun flare does. The share is the visible count divided by 64.
  A point off the screen counts as hidden. An empty rectangle has the share 0.
- With a gain other than 0, the alpha is multiplied by share x gain. It is 0 when the nearest corner is before the near plane.
- With a gain of 0, the alpha stays while at least one point is visible, and becomes 0 otherwise. All corners must lie between the near and the far plane.
- The factor starts at 1 in each update. There is no smoothing. An element with alpha 0 does not draw, but it still ages.
- The depth is that of the present frame: the zone and the actors draw before the elements, and the query waits for its result.
- 3999 generators have the command. Most have a half size of 0.05 to 0.7 and a gain of 1. 192 have a gain of 0.

Kuluu measures the boxes of all such elements in one draw after the opaque pass (`kuluu-render-gfx/src/visible_share.rs`). Differences:

- The counts come back 1 to 3 frames later. Until then an element takes the last share of its generator, and a new generator draws nothing.
- One frame measures at most 1023 boxes.
- Kuluu has no far plane, so the far test for a gain of 0 is absent.
- The wasm viewer cannot read the depth, so it draws these elements without the factor. The same occurs when no answer comes for 60 frames.

## Beam end points (creation `0x7B`)

Read from: attach refresh `0x10053E60`, frame `0x1003BE10` (table `0x1003C650`), body point `0x1003BA20`, basis `0x1003B980`.

- The payload is two vectors. The first belongs to the body point on the source actor and the second to the one on the target actor.
  This does not depend on the direction of the beam.
- Each vector is in game axes, turned about y by the facing of its own actor. It has no scale. y is negative upward.
- The attach refresh adds the vectors in each update, so a beam follows both actors.
- Four attach modes in use join the two points. The X axis of the frame then runs from the start point to the end point:

| Mode | Uses with `0x7B` | Start | Length |
| ---: | ---: | --- | --- |
| 3 | 75 | source | the distance replaces the X position scale |
| 6 | 10 | target | the distance replaces the X position scale |
| 13 | 6 | source | not used |
| 18 | 85 | target | not used |

- The other modes with the command (1, 2 and 4: 29 uses) pass no vector, so it has no effect there. This includes most parts of file 3165.
- Before this change Kuluu gave modes 13 and 18 a frame without a turn, at the source point or at a ring point of the target.
  Now they have the frame of the table, also without `0x7B` (131 and 849 uses).
- Body references 49, 50 and 51 select the nearest ring point. The reference adds the vector before it compares the distances. Kuluu adds it after.
- Without a target the reference makes an identity frame. Kuluu uses the caster as the target, as it did before.
- Modes 16 and 26 also join two points: see [attach frames](#attach-frames-of-the-rare-modes). No generator with `0x7B` uses them.

## Attach frames of the rare modes

Read from: frame `0x1003BE10`, table `0x1003C650`, body point `0x1003BA20`, reference matrix `0x1003BD90`, two-point basis `0x1003B980`,
look target `0x100845E0` to `0x10098360`. A door has its own point and matrix functions (`0x100ACAB0`, `0x100ACB50`).
"Source" is the actor of the routine. Each frame is identity when its actor is missing.

| Mode | Uses | Place | Turn | Kuluu before |
| ---: | ---: | --- | --- | --- |
| 11 | 26 | source reference of the source | X along the horizontal bearing of the Z axis of that reference | no turn |
| 12 | 95 | target reference of the target | the same, for the target reference | target ring point, no turn |
| 16 | 4 | source reference of the source | X toward the target reference of the same actor; the distance replaces the X position scale | no turn, no stretch |
| 19 | 9 | point 2 (nameplate) of the target, 0.18 yalms lower | none | source feet or point |
| 21 | 15 | world origin | the turn of the voyage matrix of a ship zone | no turn |
| 26 | 192 | source reference of the source | X toward the target reference of the actor that the source looks at | no turn |

- Modes 11 and 12 follow the turn of a joint but stay upright. Modes 9 and 10 take the whole matrix.
- All uses of mode 12 are on doors: steam doors of Oldton and Newton Movalpolos, and the memory streams of Promyvion and Apollyon (`snwg`).
  Reference 0 of a door is its root part, so the frame turns with the door. Without the turn, a door that faces east has its steam to the side.
- Mode 11 is in weapon skill file 3455, monster and pet skills (49489, 50227, 87034, 87064, 87068 and 87070) and one smoke of file 111.
- Mode 16 is a line along the tail of a monster: `po10` and `po11` in file 51015 and two parts of file 60797.
- Mode 19 is only in `damv` of file 27, the damage digits. Kuluu draws the digits with other code; the frame now agrees with the reference.
- Mode 21 is the sky of zone 1 (file 101). The sky turns with the ship, and update `0x50` moves it with the camera.
- Mode 26 is on models 3500 to 3563, each a flat picture of a place that turns to the player it looks at.
  The look target is the actor of the face target index of the position update. Without one, the target of the routine is used.
  Kuluu uses the cursor target for the own character, as the head turn does.
- Modes 22 to 25 and 27 are modes 3 to 6 and 18 with the look target. No installed file uses them, or mode 17 (mode 16 on the target).
- Modes 7 (4 uses) and 8 (1 use) take the camera turn at a body point. Kuluu still places them without a turn.
- Not known: where a player meets the picture models.

## Light at the attached actor (creation `0x8F`)

- The command multiplies the colour of the new element, as creation `0x90` does (`0x1004F5AC`). The term is the ambient light plus the sun or moon light.
  The brighter sum wins, and indoors always the sun. Only the source of the light record differs.
- `0x8F` asks the source actor of the attach record for its area (virtual call `+0x188`) and looks for that area in the list of the zone (`0x10189F90`).
  An area that is not in the list gives the record of the current area.
- The source actor is used in each attach mode, so a part at the target (mode 2, 318 uses) also takes the light of the source.
- Without a source actor the command does nothing. The colour stays as stored.
- The command runs once, at creation. A live element keeps its colour when the actor changes area or the hour changes.
- 12821 of 13277 uses have attach mode 1. No generator has both commands.
- Kuluu reads the light in each tick from the ground record under the actor. Foot marks and water rings have no actor record in Kuluu,
  so they use the ground under their start point.

## Banking (creation `0x87`, update `0x64`)

- Creation `0x87` (`0x1004FE79`) stores the position of the new element and clears a stored movement.
- Update `0x64` takes the movement since the update before, in the frame of the generator.
  Its angle is the bearing of this movement (atan2 of z and x) minus the bearing of the stored movement. Then it stores both.
- So the command does not turn the element to its heading. It leans the element by the rate of its turn.
- The payload has three factors: x, y and z. A factor that is not 0 replaces that rotation by factor x angle.
  A result outside half a turn moves by one whole turn. A factor of 0 leaves that rotation alone.
- 155 of 173 installed generators have only an x factor: -30 (85), -20 (47) or -10 (23). One has -30 and a y factor of 1. 17 have three zeros.
  A bird that turns 1 degree in each tick of 1/30 s leans by 30 degrees.
- A movement of 0 has the bearing 0. So the lean is 0 in that tick, and in the next tick it is factor x the whole bearing.
  The first tick of an element has no stored movement, and does the same. Kuluu keeps the lean at 0 in both ticks.
- The angle belongs to one tick of the reference. Kuluu collects shorter steps until a tick is full.

## Body stages

These stages set one value of the routine's actor. The value stays until another stage, or a new actor, resets it.

### Auto-run starts (stage `0x9A`)

- Bit 0 of the dword at `+8` is the flag. Value 1 turns the auto-run starts off, and 0 turns them on.
- A model load first starts the auto-run effects (`0x10085060`) and then runs `init` (`0x100D0D70`, `0x100D0FC0`).
  So the flag that an `init` sets does not stop the effects of the first load.
- The flag stops the starts of a later load: a new model or a new equipment part on the same actor.
- It also stops the restart after the actor returns from hiding (`0x10085990`, `0x10085A10`, `0x10085AD0`).
- Effects that run already go on. A routine can start an auto-run effect by its name while the flag is set.
- In Kuluu, generators that start with their resource (attach modes 0 and 20) still start. The flag covers the model-load starts only.

### Target arrow point (stage `0x9E`)

- The byte at `+8` is a skeleton reference id. The arrow over the target points at that point (`0x100D06F0`, from `0x10151660`).
- It is the counterpart of stage `0x9F`, which sets the point of the name.
- The files set it in `init`, and model file 2614 also in `ini1`, `ini2`, `ids0` and `sp10`.

### Anchor lift (stage `0xB4`)

- The float at `+8` moves the name and the target arrow in DAT yalms for the duration. The size of the body does not scale it.
- All 8 files are the `cst0` routine of the ninjutsu cast, one for each race. The value is -1.5, which is up, for 600 frames.

### Body size (stage `0x99`)

- The float at `+8` replaces the size class of the actor on all three axes. The event size command writes the same value.
- A value of -1 removes it. All 7 files set it in `init`: monster models 471 to 475, 760 and 2179.
- None of the 7 files has a body. Their `init` names one by look stages (`0x8D` to `0x96`) or by a model id (`0x98`).
  The actor keeps the size with that body: the name of model 471 stands 1.25 times as high as without it (observed in the reference).
- So Kuluu reads the size when it picks the body for such a file. Model 760 also sets stage `0x9A`, which Kuluu reads at the same point.

### Death routine (stage `0xAC`)

- Bit 0 of the dword at `+8` selects the routine of the next death: `dead` for 0, `1ead` for 1 (`0x1008CB1D`).
- `main` of file 50713 sets 1. The `1ead` of files 2461 to 2469 sets 0 again at frame 10.

### Forced steps (stage `0xBC`)

- For the duration, each foot that lands makes a step. The tests for travel and for the idle motion are skipped (`0x100D4E61`).
- Three files run it in `dead`, for 436 frames, so a falling body makes its steps.

### Bent picture (stages `0x48` and `0x49`)

- `0x48` acts on the source actor and `0x49` on the target (`0x1005B447`). The value is `+0x744`, 0.1 at first.
- The stage turns on a second draw of each body part, after its normal draw (`0x100D6D30`, `0x1002B6E0`, `0x1002DC10`).
- The second draw puts the picture of the scene on the body (`0x10025330`). Each body point takes the pixel of another point in camera space:
  two times the value to the right and two times the value down, in yalms. A far body thus bends the picture less.
  - The body setup adds the projected shift to the texture matrix after the matrix halves clip space, so the shift counts twice.
    The texture axis points down, so the vertical part goes down (`0x1002BA23` to `0x1002BAD3`). An earlier version of this chart said "up" and one time the value.
- When the copy is made:
  - `[0x1045781C]+0x194` is the scene target itself, not a copy (created at `0x100115A8`).
  - The body setup copies it into one full-size texture that all bodies share (`0x10025870`). The caller is the draw of one body, before its first part.
  - The copy thus holds everything drawn before this body: the zone and the earlier bodies. It never holds the body itself or a later body.
- A body with a draw opacity below 1 draws into an empty off-screen picture (`0x1001D240`). That picture then goes over the scene at the draw opacity (`0x1001D3B0`).
  Both draws of each part go into it. The shifted picture thus fades with the body, and a body at alpha 0 shows nothing at all.
- The strength of the second draw is the opposite of the body alpha. With `t = (0x80 - alpha of the body colour) / 255`:
  - The first texture stage gives `2 * t`, and the second gives 4 times that times `t`. Each is at most 1.
  - The strength is 0 at alpha 0x80, 0.5 at 0x40 and 1 at 0x25 and below. The stage alone shows nothing on a normal body.
  - The draw adds the picture times its strength to the body colour, which then has a limit of 1. The body fog applies to the picture.
  - This counts the alpha of the scene target as 1. The opaque draws of the zone and of bodies write 1. Water and the sky were not read.
- The value moves in a straight line to the end value over the duration (`0x100612B0`).
  At the end, a value of 0 turns the draw off. Another value leaves it on, so a later fade of the same actor also shows it (`0x100611E0`).
- The files pair it with a colour fade. `pop1` of file 0 holds the value at 0.1 for 180 frames while the body fades from alpha 0 to normal.
  A server sends `pop1` with position mode 6 (s2c `0x05B`).
- Applied since 2026-12-30 (`body_scene_shift.rs`, `body_scene_copy.rs`, `skinned_ffxi.wesl`). No trial.
  - The parts of a fading body add the picture in their own draw. A copy of the scene runs just before them.
  - An outlined body shows no picture in Kuluu. The own Invisible and an event opacity do not raise the strength.
- Not read: which actors start with the draw on, and the strength while the glow of stage `0x46` also runs.

### Push (stage `0x6E`)

- A positive value moves the actor forward along its heading for the duration, in yalms per second (`0x100AAD40`, `0x100AADF0`).
- Only 43 mount files hold it, in `cdam` and `coff`. In `coff` it starts at frame 2 (frame 102 for a chocobo) and lasts 72 frames.
  The speed is 12 for a chocobo and 10 for the other mounts.
- A dismount always runs `coff`, on the rider and on the mount (state 15 of `0x1008B460`).
- No code of the client and no routine of another file names `cdam`. The search covered the code and every installed DAT file.
  Only a server packet that carries the name can start it, and LandSandBoat sends none. So `cdam` never replaces `coff`.
- The rider takes its `coff` from a file that depends on the mount (`0x100D2800`): offset 0 of the race's action files for a chocobo,
  3 for a chocobo in a past zone, and 5 for the other mounts.
- The `coff` at offset 5 has no dismount clip. The rider becomes invisible (colour alpha 0) when it starts, and fades in over 80 frames in `idl?`.
- Applied since 2026-12-30 to every mount (`mount_departure.rs`). A mount of an event still goes with its event.

### Trust race (stage `0xB7`)

- The older reading as an animation sub value was wrong. The byte (`+0xEF`) is the race that an equipped look carries, 1 to 8.
- The race selects the race row of the weapon-skill files and of the server-routine files (`0x10084420` and its callers).
- A server update sets the race of a model look to 0, or to 3 for models `0x213` to `0x228` (`0x1009C9D0`). It skips an actor whose routine set a race.
- A value of 0, or an update to look size 5, 6 or 7, gives the race back to the server.
- All 76 files set it in `init`.

### Motion from the routine's file (stage `0xB8`)

- The flag matters only for a Motion stage whose id ends in `?`. An id that ends in a digit (`wz20`) always takes the clip of the
  routine's file first, then the own clip (`0x1005CD7B`).
- With the flag, an id with `?` plays the clip that the file of its routine holds. Look sizes 6 and 7 do that without the flag.
- Without the flag, an id with `?` takes each layer from the first of these sources that holds it (`0x100CD920`):
  1. The motion files that the actor has loaded (`+0x7E4`), the newest first: idle, battle, weapon, ability, emote, event, rider and fishing files.
  2. The file of its look (`+0x864`), then its base model (`+0xB4`).
- The file of the routine is thus used only when it is one of the loaded motion files. The play rate still comes from its clip.
- Kuluu takes the clip of the routine's file first for every actor. A scan listed the files with no skeleton that hold a `?` id and its clip.
  By file id, the large groups are battle, ability, emote and event motion files, which the actor loads. The clip is then the same, so no code changed.
  About 20 smaller files outside those groups (2060, 2305 to 2308, 52179 to 52971) were not traced to their loader.
- Not checked: an event that runs a routine of such a file on an actor that did not load it. The reference then plays the own clip or none.

### Weapons at rest (stage `0xB6`)

- The low bit of the value at `+8` sets a flag on the actor (`0x1005BF36`, bit 22 of `+0x840`). The flag stays until another stage clears it.
- Only the start of an idle, walk or run motion reads it (`0x100C87AF`). An actor with the flag then shows weapon parts 0 and 1,
  the two hands, and hides part 2, the ranged weapon. The reference does the same for an engaged actor without the flag.
- An actor that is not engaged and has no flag keeps what the last `0x75` stage set.
- The motions `grd0`, `air0` and `hai0` set the flag. `ket0`, `tyk0`, `abi0`, `jmp0` and `dmg2` clear it. All are in files 62786, 69517 to 69519 and 69526.
- The stage draws nothing itself. The two part functions (`0x100D5F10`, `0x100D60E0`) also start the glow routines `!w01` and `!w02`.
- Applied since 2026-12-30 (`RestingWeapons` in `model_slot_visibility.rs`).

### Lock-on point (stage `0xAD`)

- The byte at `+8` (`+0x8A8`) selects the body point of a target. A camera that is locked on that target aims at the height of the point.
- An earlier version of this chart said that the followed body itself uses the value. That was wrong.
- The height is read once, when the lock starts (`0x100C5440`, `0x100C54C0`), by `0x100D6670`. Two camera functions use it while the lock holds:
  - The chase camera (`0x1001EE60`) looks at the middle between this height and reference 13 of the player.
  - The first-person camera (`0x10020BA0`) looks at the height itself.
- Without the stage, the target aims at reference 7. A model with movement type 1 (sliding) or 2 (large) in its Info chunk
  aims at 0.8 of the height of reference 5.
- Doors and transports (client look sizes 3 to 5) do not set a height. The camera then keeps the height of the lock before.
- A Tarutaru player (race 5 or 6) takes 0.8 of the height, whatever the target is.
- 14 model files set it, in `init` or in the `nam0` that `init` calls: point 2 (above the head) in 6 files, 12 in 4, 46 in 3 and 28 in 1.
- Applied since 2026-12-30 (`lock_target_anchor.rs`), with the 0.8 rules.

### Free camera point (stage `0xBD`)

- The byte at `+8` (`+0x8A9`) selects the body point that the free chase camera looks at while it follows this body (`0x1001F325`).
- The look-at height is the height of the point, read in each frame. It replaces `0.6 * H` of the body. First person does not use it.
- Files 53212 and 53252 (models 2917 and 2957) set point 31 in `init`. Only the own character in a costume can show it.
- Applied since 2026-12-30 (`camera_collision.rs`).

## No visible effect in the reference

| Files | Command | Why |
| ---: | --- | --- |
| 1672 | stage `0x50` | no effect; default exit `0x1005AC96` |
| 593 | generator life `0x5D` | outside the table of `0x100496F0`; no effect |
| 99 | expiry `0x04` | `0x1004E7AA`: gives back the held point list; memory only |
| 91 | update `0x3B` | `0x1004BEE7`: writes the alpha of the highlight colour (creation `0x5F`). It scales the alpha of the highlight texture, which no draw stage reads. |
| 25 | creation `0x88` | `0x1005156D`: writes a value at element `+0x160`; no reader in the element code (`rf 0x160 --refs`) |
| 14 | creation `0x9D` | `0x1004FFC4`: copies the order offset of the parent; draw order only |
| 6 | expiry `0x07` | outside the table of `0x1004E720`; no effect |
| 6 | stage `0x74` | default exit; no effect |
| 6 | update `0x65` | default exit `0x1004B87E`; no effect |
| 2 | stage `0x39` | default exit; no effect |
| 2 | update `0x47` | default exit; no effect |
| 1 | stage `0x35` | default exit; no effect |
| 1 | stage `0x37` | default exit; no effect |
| 1 | stage `0x38` | default exit; no effect |

- Header bit `0x40000000` has no reader. See [the emission chart](effects-generator-emission-and-blend.md).
- Stages `0x31` and `0xA2` are labels that other code reads. Kuluu handles both.

## Unknowns

| Files | Where | What was read |
| ---: | --- | --- |
| 253 | creation `0x01`, first word (`0x40000`) | `0x10040C20` passes the inverse of the bit to the water and distortion draw `0x10184D30`, which skips one state change. `0x10045920` also tests it. Mostly clouds, sun and stars. The visible result is not known. |
| 50 | creation `0x01`, first word (`0x80000000`) | No reader was found in the element code. The search covered loads of `+0x10C` and byte loads of `+0x10F`. |
| 61 | creation `0x01`, first word (`0x40000000`) | The same search found no reader. |
| 10 | stage `0x86`, `0x1005968F` | Sets entity bit `+0x128` `0x80` on the source (Invisible, Hide). No reader was found. |

- The lock-on height for a rider as the target. Kuluu keeps its fixed height in first person.
- The point that the target arrow takes before an actor runs stage `0x9E`. Kuluu keeps the above-head point.
- Whether a cast that ends early also ends the `0xB4` lift. Kuluu ends it with the routine.
- Whether the name of a rider stays raised while it dismounts from a mount other than a chocobo. Kuluu keeps it raised until its `coff` ends.
- The scan gives one length for each stage except `0x39` and `0x6B` (3 or 4 words). No length selects a different handler.

## Not read: fewer than 5 files

generator life `0x0E` 2, generator life `0x10` 3, stage `0x49` 2, update `0x30` 3, update `0x61` 3, update `0x66` 2, stage `0x7B` 4, stage `0xC0` 3, stage `0x7E` 2, stage `0xA6` 2, stage `0xAB` 2, stage `0xC3` 2, stage `0xC2` 1, stage `0xA1` 1, stage `0xAF` 1, update `0x6A` 2, creation `0x86` 1, creation `0x57` 1, creation `0x7E` 3, creation `0x7F` 2.

- From this list, life `0x0E` and `0x10`, stage `0x49`, updates `0x30`, `0x61` and `0x66` belong to the rows above and share their Beads.
