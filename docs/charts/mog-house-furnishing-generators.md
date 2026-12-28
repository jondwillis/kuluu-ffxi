# Mog House furnishing generators

Static reading of game build 2026-11-02 (`30261102_0`). No client or server was run.

## Mature flowerpot glow generators

### Question

Which code starts the generators of a mature flowerpot plant model, and what can skip some or all of them?

### Rule

- The plant is a separate model actor, not part of the pot. The furnishing update creates it when the item's stage byte differs from the cached one and is above 0.
  A stage change destroys the old plant actor and builds a new one.
- The model file is read from the DAT at creation, and the actor binds to it in the same call. File 33171 (`0x8193`) is `ROM/76/9.DAT`.
- No routine starts these generators. The file holds no scheduler resource, so the actor's later `init` request has nothing to run.
- At bind, the actor starts every generator in the model's directory that has the auto-run flag (flag word bit 12) and an allowed type.
  All seven (`kah1`..`kah3`, `fl00`..`fl03`) are type 1 with the flag set. So all seven instances are started together.
  The same pass first removes older generators of this directory on this actor. A second pot with the same plant does not remove them.
- Each generator tests its own condition list on each update, before it creates an element.
  `fl00` has no distance condition. The other six carry condition `0x0A` with maximum 10.0, minimum 0 and no kill flag.
- Condition `0x0A` measures from the camera to the generator position. Above 10.0 (or below the minimum), no element is created on that attempt.
  The generator stays alive and tries again after its interval, so it resumes when the camera comes within 10.0.
  Elements already created live out their life. So six glows die out within about 90 frame units and `fl00` continues.
- The test position is the local offset of the generator's setup command, about `(0, -0.48, 0)`, until the generator has its own transform.
  The transform is allocated when the first element is created. So a generator that never emitted is tested against the untransformed offset.
- There is no hour test. The condition lists hold only `0x11` (which suppresses nothing) and, on six, `0x0A`.
- Interval between attempts: `kah3` 50, `kah1`, `kah2`, `fl00`, `fl02`, `fl03` 40, `fl01` 35 frame units. Element life: 80 to 100.
- Generator lifetime is 0, which means no expiry.

### Load order

The set of started generators does not depend on load order: the file is read and bound in one call.
The result can still differ between zone-ins, because the distance test reads the camera on each update.
An element whose setup mesh (`hit8`, not in this file) has no resolved handle is not created. That would affect all seven, `fl00` included.

### Inputs

Camera position, the plant's generator position, the item's stage byte, and the DAT file of the stage's model.

### Where read

- Furnishing creation `0x101CE980`; plant creation in `0x101CF030` (model index `0x101D7490`, file id `0x101CE3D0`).
- Actor load and bind `0x100C41B0`, `0x100C4410`, `0x100C4290`; per-update `init` request `0x100C47F0`.
- Auto-start pass `0x10085060`; removal of older instances `0x10053A00`; instance creation `0x100536C0`, activation `0x100531D0`.
- Generator resource load `0x10047C30`, `0x10047CE0`; update task `0x10054220`; condition list and emission `0x100496F0`
  (`0x0A` handler at `0x100497AE`, position `0x10049520`); element creation `0x1004E8D0`.
- DAT: chunk type 5. Condition list offset at chunk `0x80`, setup list at `0x84`, flag word at `0x78`, interval at `0x74`.

### Unknowns

- That the camera object at `0x10015250` holds the eye position at `+0x44`, not another point, is inferred.
- What the generator transform holds after the first element (the pot position or an element position) was not followed to the write.
- Whether the first update can emit before the plant actor has its placed position was not settled.
- A sample with no generator running is not explained: `fl00` has no condition that stops it.
- The two bind guards (actor virtual `+0x124`, and actor byte `+0xB2` bit 1) were not followed to their writers for this actor.
- Whether the update task pauses when the actor is hidden or culled was not read.
- No global limit on live generators or elements was found; pool exhaustion behaviour was not followed.
- The model ids of other plants and stages were not decoded; this chart covers file 33171 only.
